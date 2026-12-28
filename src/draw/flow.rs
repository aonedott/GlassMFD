//! Works out where every box goes. The sums for rows, columns and grids are taffy's; this tells it about our boxes and measures text.
use super::letters::Run;
use super::style::{Show, kept};
use super::{Area, Doc, Place, RUN, TOP};
use taffy::prelude::*;
use taffy::{
    Baselines, Cache, CacheTree, CalcHandle, ExpandedLengthPercentage, LayoutBlockContainer, LayoutContainingBlock, LayoutFlexboxContainer, LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree, RunMode, TraversePartialTree,
    compute_block_layout, compute_cached_layout, compute_flexbox_layout, compute_grid_layout, compute_leaf_layout, compute_oof_layout, compute_root_layout,
};

#[derive(Default)]
pub struct Flow {
    pub cache: Cache,
    layout: Layout,
    hoisted: Vec<NodeId>, // boxes placed in this one that stand deeper in the tree
    from: Option<(f32, f32)>,
    under: Option<f32>, // the height it was a share of last
    pub stale: bool, // its list of boxes or its letters have to be made again
    pub wide: f32,   // the room its text was last put in
}

pub fn padding(l: LengthPercentage, whole: f32) -> f32 {
    match l.expand() {
        ExpandedLengthPercentage::Length(px) => px,
        ExpandedLengthPercentage::Percent(p) => p * whole,
        ExpandedLengthPercentage::Calc(h) => kept(h, whole),
    }
}

impl Flow {
    pub fn long(&self) -> f32 {
        self.layout.size.width
    }
    pub fn tall(&self) -> f32 {
        self.layout.size.height
    }
    pub fn inside(&self) -> (f32, f32) {
        let l = &self.layout;
        let edge = |a: Rect<f32>| (a.left + a.right, a.top + a.bottom);
        let (b, p) = (edge(l.border), edge(l.padding));
        ((l.size.width - b.0 - p.0).max(0.), (l.size.height - b.1 - p.1).max(0.))
    }
}

pub struct Kids<'a>(std::slice::Iter<'a, usize>);
impl Iterator for Kids<'_> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        self.0.next().map(|&n| n.into())
    }
}

impl TraversePartialTree for Doc {
    type ChildIter<'a> = Kids<'a>;
    fn child_ids(&self, n: NodeId) -> Kids<'_> {
        Kids(self.nodes[usize::from(n)].boxes.iter())
    }
    fn child_count(&self, n: NodeId) -> usize {
        self.nodes[usize::from(n)].boxes.len()
    }
    fn get_child_id(&self, n: NodeId, i: usize) -> NodeId {
        self.nodes[usize::from(n)].boxes[i].into()
    }
}

impl Doc {
    fn looks(&self, n: NodeId) -> &taffy::Style {
        &self.nodes[usize::from(n)].style.as_ref().unwrap().layout
    }

    fn leaf(&mut self, n: usize, inputs: LayoutInput) -> LayoutOutput {
        let style = self.looks(n.into());
        if self.nodes[n].tag == "svg" {
            let ratio = self.view_box(n).map(|v| v[2] / v[3]);
            let sized = !style.size.width.is_auto();
            return compute_leaf_layout(inputs, style, kept, |known, room| {
                // A drawing without a size takes what there is, and keeps its shape.
                let least = (sized && room.width == AvailableSpace::MinContent).then_some(0.);
                let w = known.width.or(least).or(known.height.zip(ratio).map(|(h, r)| h * r)).or(room.width.into_option()).unwrap_or(300.);
                // One that takes a share of the room that is left over asks for no more than it starts with, as in browsers.
                let base = style.flex_basis.into_option().filter(|_| style.flex_grow > 0.);
                Size { width: w, height: known.height.or(base).unwrap_or_else(|| ratio.map_or(150., |r| w / r)) }
            });
        }
        let none = Run::default();
        let run = self.nodes[n].run.as_deref().unwrap_or(&none);
        let mut out = compute_leaf_layout(inputs, style, kept, |known, room| {
            let wide = known.width.unwrap_or(match room.width {
                AvailableSpace::Definite(w) => w,
                AvailableSpace::MinContent => run.least(),
                AvailableSpace::MaxContent => f32::INFINITY,
            });
            let (w, h) = run.measure(wide);
            // Browsers count in 64ths of a pixel, and round text up so that it always fits.
            Size { width: (w * 64.).ceil() / 64., height: h }
        });
        if !run.glyphs.is_empty() {
            let whole = inputs.parent_size.width.unwrap_or(0.);
            let edge = |l: LengthPercentage| padding(l, whole);
            out.baselines = Baselines::from_first(Some(edge(style.padding.top) + edge(style.border.top) + run.first_base()));
        }
        out
    }

    pub(super) fn flow(&mut self) {
        let (w, h) = self.size;
        compute_root_layout(self, TOP.into(), Size { width: AvailableSpace::Definite(w), height: AvailableSpace::Definite(h) });
    }

    /// Gives every box its place on the screen, and collects the spots that have to be painted again.
    pub(super) fn spread(&mut self, n: usize, (ox, oy): (f32, f32), clip: Area, mut effect: u64, spots: &mut Vec<Area>) {
        let node = &mut self.nodes[n];
        let l = node.flow.layout;
        let (ox, oy) = node.flow.from.take().unwrap_or((ox, oy));
        let s = node.style.as_deref().unwrap();
        let (w, h) = (l.size.width, l.size.height);
        let (x, y) = (ox + l.location.x + s.shift.0.of(w), oy + l.location.y + s.shift.1.of(h));
        // All that stick do so at the top of what scrolls them.
        let y = if s.layout.position == taffy::Position::Sticky { y.max(clip.t as f32) } else { y };
        node.at = Place { x, y, w, h };
        node.clip = clip;
        node.inner = node.flow.inside();
        let mut ink = Area { l: x.round() as i32, t: y.round() as i32, r: (x + w).round() as i32, b: (y + h).round() as i32 };
        let mut grow = |a: Area| ink = ink.with(a);
        for sh in s.shadow.iter().filter(|s| !s.inside) {
            let far = sh.blur + sh.spread;
            grow(Area { l: (x + sh.x - far).floor() as i32, t: (y + sh.y - far).floor() as i32, r: (x + w + sh.x + far).ceil() as i32, b: (y + h + sh.y + far).ceil() as i32 });
        }
        if s.skew != 0. {
            let more = (s.skew.abs() * h / 2.).ceil() as i32;
            grow(Area { l: x as i32 - more, t: y as i32, r: (x + w).ceil() as i32 + more, b: (y + h).ceil() as i32 });
        }
        if let Some((w0, away, ..)) = s.outline {
            let far = (w0 + away).ceil() as i32;
            grow(Area { l: x as i32 - far, t: y as i32 - far, r: (x + w).ceil() as i32 + far, b: (y + h).ceil() as i32 + far });
        }
        if let Some(run) = &mut node.run
            && !run.glyphs.is_empty()
        {
            let wide = node.inner.0;
            if node.flow.wide != wide || run.lines.is_empty() {
                node.flow.wide = wide;
                run.place(wide);
            }
            let glow = s.letters.shadow.iter().map(|s| s.blur + s.x.abs().max(s.y.abs())).fold(0., f32::max);
            let (tx, ty) = (x + l.border.left + l.padding.left, y + l.border.top + l.padding.top);
            for line in &run.lines {
                let g = &run.glyphs[line.from..line.to];
                let big = g.iter().map(|g| g.size).fold(0., f32::max);
                let long: f32 = g.iter().map(|g| g.wide).sum::<f32>() + run.cut.map_or(0., |c| c.wide);
                let side = big * 0.15 + glow + 1.;
                grow(Area { l: (tx + line.x - side).floor() as i32, t: (ty + line.base - big - glow).floor() as i32, r: (tx + line.x + long + side).ceil() as i32, b: (ty + line.base + big * 0.35 + glow).ceil() as i32 });
            }
        }
        ink = ink.cut(clip);
        let mut inner = clip;
        if s.hides || node.tag == "svg" {
            inner = clip.cut(Area {
                l: (x + l.border.left).round() as i32,
                t: (y + l.border.top).round() as i32,
                r: (x + w - l.border.right).round() as i32,
                b: (y + h - l.border.bottom).round() as i32,
            });
        }
        let mix = |a: u64, b: u64| (a ^ b).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        let mut stamp = effect;
        for v in [x, y, w, h, node.scroll.0, node.scroll.1, node.long.0, node.long.1] {
            stamp = mix(stamp, v.to_bits() as u64);
        }
        for v in [clip.l, clip.t, clip.r, clip.b, node.turn as i32] {
            stamp = mix(stamp, v as u32 as u64);
        }
        if stamp != node.stamp {
            if node.ink == ink && let Some(hole) = node.hole() {
                super::paint::around(ink, hole, |part| spots.push(part));
            } else {
                spots.extend([node.ink, ink]);
            }
            (node.stamp, node.ink) = (stamp, ink);
        }
        if s.opacity < 1. || s.bright != 1. || !s.clip.is_empty() || s.mask.is_some() {
            effect = stamp;
        }
        if node.tag == "svg" {
            self.redrawn(n, spots);
        }
        let node = &mut self.nodes[n];
        let s = node.style.as_deref().unwrap();
        let scrolls = s.scrolls.0 || s.scrolls.1;
        let pad = l.padding;
        for h in std::mem::take(&mut node.flow.hoisted) {
            self.nodes[usize::from(h)].flow.from = Some((x, y));
            self.nodes[n].flow.hoisted.push(h);
        }
        if scrolls {
            // How far the contents reach, with the empty edge after them.
            let (mut right, mut end) = (0f32, 0f32);
            for &k in &self.nodes[n].boxes {
                let k = &self.nodes[k];
                if !k.style.as_ref().unwrap().layout.position.is_out_of_flow() {
                    let l = &k.flow.layout;
                    (right, end) = (right.max(l.location.x + l.size.width + l.margin.right), end.max(l.location.y + l.size.height + l.margin.bottom));
                }
            }
            let node = &mut self.nodes[n];
            let beyond = |on: bool, to: f32, size: f32| if on && to - size > 0.5 { (to - size).round() } else { 0. };
            node.long = (beyond(true, right + pad.right, w - l.border.right), beyond(true, end + pad.bottom, h - l.border.bottom));
            node.scroll = (node.scroll.0.min(node.long.0), node.scroll.1.min(node.long.1));
        }
        let from = (x - self.nodes[n].scroll.0, y - self.nodes[n].scroll.1);
        let mut all = ink;
        for i in 0..self.nodes[n].boxes.len() {
            let k = self.nodes[n].boxes[i];
            self.spread(k, from, inner, effect, spots);
            all = all.with(self.nodes[k].all);
        }
        self.nodes[n].all = all;
    }
}

impl LayoutPartialTree for Doc {
    type CoreContainerStyle<'a> = &'a taffy::Style;
    type CustomIdent = String;
    fn get_core_container_style(&self, n: NodeId) -> &taffy::Style {
        self.looks(n)
    }
    fn set_unrounded_layout(&mut self, n: NodeId, layout: &Layout) {
        self.nodes[usize::from(n)].flow.layout = *layout;
    }
    fn resolve_calc_value(&self, v: CalcHandle, whole: f32) -> f32 {
        kept(v, whole)
    }
    fn compute_child_layout(&mut self, n: NodeId, mut inputs: LayoutInput) -> LayoutOutput {
        let s = self.nodes[usize::from(n)].style.as_ref().unwrap();
        if s.thin && inputs.known_dimensions.width.is_none() && inputs.available_space.width.into_option().is_none() {
            // What is in it has no say in how wide it is.
            let (p, b) = (s.layout.padding, s.layout.border);
            inputs.known_dimensions.width = Some([p.left, p.right, b.left, b.right].map(|l| padding(l, 0.)).iter().sum());
        }
        if s.flat && inputs.known_dimensions.height.is_none() && s.layout.size.height.is_auto() {
            inputs.known_dimensions.height = Some(0.);
        }
        compute_cached_layout(self, n, inputs, |doc, id, inputs| {
            let n = usize::from(id);
            let node = &doc.nodes[n];
            let mut out = if node.tag == RUN || node.boxes.is_empty() {
                doc.leaf(n, inputs)
            } else {
                match node.style.as_ref().unwrap().show {
                    Show::Flex => compute_flexbox_layout(doc, id, inputs),
                    Show::Grid => compute_grid_layout(doc, id, inputs),
                    _ => compute_block_layout(doc, id, inputs, None),
                }
            };
            if inputs.run_mode == RunMode::PerformLayout {
                compute_oof_layout(doc, id, &mut out);
            }
            out
        })
    }
}

impl LayoutContainingBlock for Doc {
    type OofItemStyle<'a> = &'a taffy::Style;
    fn get_oof_item_style(&self, n: NodeId) -> &taffy::Style {
        self.looks(n)
    }
    fn clear_hoisted_children(&mut self, n: NodeId) {
        self.nodes[usize::from(n)].flow.hoisted.clear();
    }
    fn add_hoisted_children(&mut self, n: NodeId, list: &[NodeId]) {
        self.nodes[usize::from(n)].flow.hoisted.extend(list);
    }
}

impl CacheTree for Doc {
    fn cache_get(&self, n: NodeId, i: &LayoutInput) -> Option<LayoutOutput> {
        let node = &self.nodes[usize::from(n)];
        // The cache doesn't look at the height around a box, which one with a share of it depends on.
        if node.flow.under != i.parent_size.height { None } else { node.flow.cache.get(i) }
    }
    fn cache_store(&mut self, n: NodeId, i: &LayoutInput, o: LayoutOutput) {
        let flow = &mut self.nodes[usize::from(n)].flow;
        if flow.under != i.parent_size.height {
            flow.under = i.parent_size.height;
            flow.cache.clear();
        }
        flow.cache.store(i, o)
    }
    fn cache_clear(&mut self, n: NodeId) {
        self.nodes[usize::from(n)].flow.cache.clear();
    }
}

impl LayoutFlexboxContainer for Doc {
    type FlexboxContainerStyle<'a> = &'a taffy::Style;
    type FlexboxItemStyle<'a> = &'a taffy::Style;
    fn get_flexbox_container_style(&self, n: NodeId) -> &taffy::Style {
        self.looks(n)
    }
    fn get_flexbox_child_style(&self, n: NodeId) -> &taffy::Style {
        self.looks(n)
    }
}

impl LayoutGridContainer for Doc {
    type GridContainerStyle<'a> = &'a taffy::Style;
    type GridItemStyle<'a> = &'a taffy::Style;
    fn get_grid_container_style(&self, n: NodeId) -> &taffy::Style {
        self.looks(n)
    }
    fn get_grid_child_style(&self, n: NodeId) -> &taffy::Style {
        self.looks(n)
    }
}

impl LayoutBlockContainer for Doc {
    type BlockContainerStyle<'a> = &'a taffy::Style;
    type BlockItemStyle<'a> = &'a taffy::Style;
    fn get_block_container_style(&self, n: NodeId) -> &taffy::Style {
        self.looks(n)
    }
    fn get_block_child_style(&self, n: NodeId) -> &taffy::Style {
        self.looks(n)
    }
}
