// Minimal gRPC-over-plaintext-HTTP/2, so the app needs nothing beyond what ships with Windows.
using System;
using System.Collections.Generic;
using System.IO;
using System.Net.Sockets;
using System.Text;
using System.Threading;

class Header
{
    public string Name, Value;
    public Header(string n, string v) { Name = n; Value = v; }
}

// RFC 7541 header compression. Decodes everything; encodes only plain literals.
class Hpack
{
    static readonly string[] StaticTable = (
        ":authority|;:method|GET;:method|POST;:path|/;:path|/index.html;:scheme|http;:scheme|https;" +
        ":status|200;:status|204;:status|206;:status|304;:status|400;:status|404;:status|500;accept-charset|;" +
        "accept-encoding|gzip, deflate;accept-language|;accept-ranges|;accept|;access-control-allow-origin|;age|;" +
        "allow|;authorization|;cache-control|;content-disposition|;content-encoding|;content-language|;" +
        "content-length|;content-location|;content-range|;content-type|;cookie|;date|;etag|;expect|;expires|;from|;" +
        "host|;if-match|;if-modified-since|;if-none-match|;if-range|;if-unmodified-since|;last-modified|;link|;" +
        "location|;max-forwards|;proxy-authenticate|;proxy-authorization|;range|;referer|;refresh|;retry-after|;" +
        "server|;set-cookie|;strict-transport-security|;transfer-encoding|;user-agent|;vary|;via|;www-authenticate|"
        ).Split(';');

    // The HPACK Huffman code is canonical, so code lengths (symbols 0-256) are enough to rebuild it.
    static readonly byte[] Lengths = {
        13,23,28,28,28,28,28,28,28,24,30,28,28,30,28,28,28,28,28,28,28,28,30,28,28,28,28,28,28,28,28,28,
        6,10,10,12,13,6,8,11,10,10,8,11,8,6,6,6,5,5,5,6,6,6,6,6,6,6,7,8,15,6,12,10,
        13,6,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,8,7,8,13,19,13,14,6,
        15,5,6,5,6,5,6,6,6,5,7,7,6,6,6,5,6,7,6,5,5,6,7,7,7,7,7,15,11,14,13,28,
        20,22,20,20,22,22,22,23,22,23,23,23,23,23,24,23,24,24,22,23,24,23,23,23,23,21,22,23,22,23,23,24,
        22,21,20,22,22,23,23,21,23,22,22,24,21,22,23,23,21,21,22,21,23,22,23,23,20,22,22,22,23,22,22,23,
        26,26,20,19,22,23,22,25,26,26,26,27,27,26,24,25,19,21,26,27,27,26,27,24,21,21,26,26,28,27,27,27,
        20,24,20,21,22,21,21,23,22,22,25,25,24,24,26,23,26,27,26,26,27,27,27,27,27,28,27,27,27,27,27,26,
        30 };
    static readonly Dictionary<long, int> Codes = BuildCodes();

    static Dictionary<long, int> BuildCodes()
    {
        var map = new Dictionary<long, int>();
        long code = 0;
        for (int len = 1; len <= 30; len++)
        {
            code <<= 1;
            for (int sym = 0; sym < Lengths.Length; sym++)
                if (Lengths[sym] == len) map[((long)len << 32) | code++] = sym;
        }
        return map;
    }

    // True when the table is a complete prefix code; a single wrong length breaks this.
    public static bool TableIsComplete()
    {
        long sum = 0;
        foreach (byte l in Lengths) sum += 1L << (30 - l);
        return Lengths.Length == 257 && StaticTable.Length == 61 && sum == 1L << 30;
    }

    public static string Huffman(byte[] b, int pos, int len)
    {
        var o = new MemoryStream();
        long code = 0; int bits = 0;
        for (int i = pos; i < pos + len; i++)
            for (int k = 7; k >= 0; k--)
            {
                code = (code << 1) | (uint)((b[i] >> k) & 1);
                if (++bits > 30) throw new IOException("bad huffman data");
                int sym;
                if (Codes.TryGetValue(((long)bits << 32) | code, out sym))
                {
                    if (sym == 256) throw new IOException("bad huffman data");
                    o.WriteByte((byte)sym); code = 0; bits = 0;
                }
            }
        return Encoding.UTF8.GetString(o.ToArray());
    }

    readonly List<Header> dynamicTable = new List<Header>();
    int dynamicSize, dynamicMax = 4096;

    static int Size(Header h) { return Encoding.UTF8.GetByteCount(h.Name) + Encoding.UTF8.GetByteCount(h.Value) + 32; }

    void Evict()
    {
        while (dynamicSize > dynamicMax && dynamicTable.Count > 0)
        {
            dynamicSize -= Size(dynamicTable[dynamicTable.Count - 1]);
            dynamicTable.RemoveAt(dynamicTable.Count - 1);
        }
    }

    Header Lookup(int i)
    {
        if (i >= 1 && i <= 61)
        {
            string[] p = StaticTable[i - 1].Split('|');
            return new Header(p[0], p[1]);
        }
        if (i < 62 || i - 62 >= dynamicTable.Count) throw new IOException("bad header index");
        return dynamicTable[i - 62];
    }

    static int Int(byte[] b, ref int p, int prefix)
    {
        int max = (1 << prefix) - 1, v = b[p++] & max;
        if (v < max) return v;
        int shift = 0, x;
        do
        {
            if (shift > 21) throw new IOException("header integer too large");
            x = b[p++]; v += (x & 127) << shift; shift += 7;
        } while ((x & 128) != 0);
        return v;
    }

    static string Str(byte[] b, ref int p)
    {
        bool huffman = (b[p] & 128) != 0;
        int len = Int(b, ref p, 7);
        if (len > b.Length - p) throw new IOException("bad header string");
        string s = huffman ? Huffman(b, p, len) : Encoding.UTF8.GetString(b, p, len);
        p += len;
        return s;
    }

    public List<Header> Decode(byte[] b)
    {
        var list = new List<Header>();
        int p = 0;
        while (p < b.Length)
        {
            int c = b[p];
            if ((c & 128) != 0) { list.Add(Lookup(Int(b, ref p, 7))); continue; }
            if ((c & 224) == 32) { dynamicMax = Math.Min(4096, Int(b, ref p, 5)); Evict(); continue; }
            bool store = (c & 64) != 0;
            int idx = Int(b, ref p, store ? 6 : 4);
            string name = idx == 0 ? Str(b, ref p) : Lookup(idx).Name;
            var h = new Header(name, Str(b, ref p));
            list.Add(h);
            if (store) { dynamicTable.Insert(0, h); dynamicSize += Size(h); Evict(); }
        }
        return list;
    }

    static void PutStr(Stream o, string s)
    {
        byte[] d = Encoding.UTF8.GetBytes(s);
        if (d.Length < 127) o.WriteByte((byte)d.Length);
        else
        {
            o.WriteByte(127);
            int v = d.Length - 127;
            while (v >= 128) { o.WriteByte((byte)(v % 128 + 128)); v /= 128; }
            o.WriteByte((byte)v);
        }
        o.Write(d, 0, d.Length);
    }

    public static byte[] Encode(params string[] nameValues)
    {
        var o = new MemoryStream();
        for (int i = 0; i < nameValues.Length; i += 2)
        {
            o.WriteByte(16); // literal, never indexed
            PutStr(o, nameValues[i]);
            PutStr(o, nameValues[i + 1]);
        }
        return o.ToArray();
    }
}

// Framing shared by the client and by the simulated game used in demo mode.
abstract class Http2Connection : IDisposable
{
    protected const int DATA = 0, HEADERS = 1, RST = 3, SETTINGS = 4, PING = 6, GOAWAY = 7, WINDOW = 8, CONTINUATION = 9;
    protected const int END_STREAM = 1, END_HEADERS = 4;
    protected static readonly byte[] Preface = Encoding.ASCII.GetBytes("PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n");

    protected TcpClient tcp;
    protected Stream net;
    readonly object writeLock = new object();
    readonly Hpack hpack = new Hpack();
    public volatile bool Closed;

    protected abstract void OnHeaders(int id, List<Header> headers, bool end);
    protected abstract void OnData(int id, byte[] data, bool end);
    protected abstract void OnReset(int id, int code);
    protected abstract void OnClosed(string why);

    protected void Send(int type, int flags, int id, byte[] body)
    {
        var f = new byte[9 + body.Length];
        f[0] = (byte)(body.Length >> 16); f[1] = (byte)(body.Length >> 8); f[2] = (byte)body.Length;
        f[3] = (byte)type; f[4] = (byte)flags;
        PutInt(f, 5, id);
        Buffer.BlockCopy(body, 0, f, 9, body.Length);
        lock (writeLock) net.Write(f, 0, f.Length);
    }

    protected static void PutInt(byte[] b, int p, int v)
    {
        b[p] = (byte)(v >> 24); b[p + 1] = (byte)(v >> 16); b[p + 2] = (byte)(v >> 8); b[p + 3] = (byte)v;
    }

    protected static int GetInt(byte[] b, int p) { return b[p] << 24 | b[p + 1] << 16 | b[p + 2] << 8 | b[p + 3]; }

    protected void Credit(int id, int n)
    {
        var b = new byte[4]; PutInt(b, 0, n); Send(WINDOW, 0, id, b);
    }

    protected byte[] ReadExact(int n)
    {
        var b = new byte[n];
        for (int got = 0; got < n; )
        {
            int r = net.Read(b, got, n - got);
            if (r <= 0) throw new IOException("connection closed");
            got += r;
        }
        return b;
    }

    protected void ReadLoop()
    {
        string why = "connection closed";
        try
        {
            MemoryStream block = null; bool blockEnds = false;
            while (true)
            {
                byte[] h = ReadExact(9);
                int len = h[0] << 16 | h[1] << 8 | h[2], type = h[3], flags = h[4], id = GetInt(h, 5) & 0x7fffffff;
                if (len > 1 << 20) throw new IOException("oversized frame");
                byte[] b = ReadExact(len);
                int start = 0, end = len;
                if ((type == DATA || type == HEADERS) && (flags & 8) != 0) { start = 1; end -= b[0]; }
                if (type == HEADERS && (flags & 32) != 0) start += 5;
                if (start > end) throw new IOException("bad padding");

                if (type == DATA)
                {
                    if (len > 0) { Credit(0, len); if ((flags & END_STREAM) == 0) Credit(id, len); }
                    var d = new byte[end - start];
                    Buffer.BlockCopy(b, start, d, 0, d.Length);
                    OnData(id, d, (flags & END_STREAM) != 0);
                }
                else if (type == HEADERS || type == CONTINUATION)
                {
                    if (type == HEADERS) { block = new MemoryStream(); blockEnds = (flags & END_STREAM) != 0; }
                    if (block == null || block.Length > 1 << 18) throw new IOException("bad header block");
                    block.Write(b, start, end - start);
                    if ((flags & END_HEADERS) != 0)
                    {
                        var headers = hpack.Decode(block.ToArray());
                        block = null;
                        OnHeaders(id, headers, blockEnds);
                    }
                }
                else if (type == SETTINGS) { if ((flags & 1) == 0) Send(SETTINGS, 1, 0, new byte[0]); }
                else if (type == PING) { if ((flags & 1) == 0) Send(PING, 1, 0, b); }
                else if (type == RST) OnReset(id, GetInt(b, 0));
                else if (type == GOAWAY) throw new IOException("closed by the other side");
            }
        }
        catch (Exception e) { why = e.Message; }
        Dispose();
        OnClosed(why);
    }

    public void Dispose()
    {
        Closed = true;
        try { tcp.Close(); } catch { }
    }

    // gRPC message framing: 1 flag byte + 4 length bytes + payload.
    protected static byte[] Wrap(byte[] msg)
    {
        var b = new byte[5 + msg.Length];
        PutInt(b, 1, msg.Length);
        Buffer.BlockCopy(msg, 0, b, 5, msg.Length);
        return b;
    }

    protected static byte[] TakeMessage(ref byte[] pending)
    {
        if (pending.Length < 5) return null;
        if (pending[0] != 0) throw new IOException("compressed message not supported");
        int n = GetInt(pending, 1);
        if (n < 0 || n > 1 << 22) throw new IOException("oversized message");
        if (pending.Length < 5 + n) return null;
        var m = new byte[n];
        Buffer.BlockCopy(pending, 5, m, 0, n);
        var rest = new byte[pending.Length - 5 - n];
        Buffer.BlockCopy(pending, 5 + n, rest, 0, rest.Length);
        pending = rest;
        return m;
    }

    protected static byte[] Join(byte[] a, byte[] b)
    {
        var r = new byte[a.Length + b.Length];
        Buffer.BlockCopy(a, 0, r, 0, a.Length);
        Buffer.BlockCopy(b, 0, r, a.Length, b.Length);
        return r;
    }
}

class GrpcCall
{
    public int Status = -1;           // gRPC status code once finished
    public string Message = "";
    public byte[] Last;               // most recent message
    internal Action<byte[]> OnMessage;
    internal byte[] Pending = new byte[0];
    public readonly ManualResetEvent Done = new ManualResetEvent(false);

    internal void Finish(int status, string message)
    {
        if (Status >= 0) return;
        Message = message ?? ""; Status = status; Done.Set();
    }
}

class GrpcClient : Http2Connection
{
    readonly Dictionary<int, GrpcCall> calls = new Dictionary<int, GrpcCall>();
    readonly object startLock = new object();
    readonly string authority, passphrase;
    readonly Timer pinger;
    int nextId = 1;

    public GrpcClient(string host, int port, string passphrase)
    {
        authority = host + ":" + port;
        this.passphrase = passphrase;
        tcp = new TcpClient();
        tcp.NoDelay = true;
        var ar = tcp.BeginConnect(host, port, null, null);
        if (!ar.AsyncWaitHandle.WaitOne(3000)) { tcp.Close(); throw new IOException("connection timed out"); }
        tcp.EndConnect(ar);
        tcp.ReceiveTimeout = 15000; // pings below keep a healthy link well inside this
        tcp.SendTimeout = 5000;
        net = tcp.GetStream();
        net.Write(Preface, 0, Preface.Length);
        // ENABLE_PUSH = 0, INITIAL_WINDOW_SIZE = 1 MiB
        Send(SETTINGS, 0, 0, new byte[] { 0, 2, 0, 0, 0, 0, 0, 4, 0, 16, 0, 0 });
        var t = new Thread(ReadLoop); t.IsBackground = true; t.Start();
        pinger = new Timer(delegate
        {
            try { if (!Closed) Send(PING, 0, 0, new byte[8]); } catch { Dispose(); }
        }, null, 5000, 5000);
    }

    public GrpcCall Start(string path, byte[] request, Action<byte[]> onMessage)
    {
        var call = new GrpcCall { OnMessage = onMessage };
        var h = new List<string> {
            ":method", "POST", ":scheme", "http", ":path", path, ":authority", authority,
            "content-type", "application/grpc", "te", "trailers", "user-agent", "glasspit/1.0" };
        if (!string.IsNullOrEmpty(passphrase)) { h.Add("authorization"); h.Add("Bearer " + passphrase); }
        lock (startLock) // stream ids must reach the wire in increasing order
        {
            int id = nextId; nextId += 2;
            lock (calls) calls[id] = call;
            try
            {
                Send(HEADERS, END_HEADERS, id, Hpack.Encode(h.ToArray()));
                Send(DATA, END_STREAM, id, Wrap(request));
            }
            catch (Exception e) { call.Finish(14, e.Message); }
        }
        if (Closed) call.Finish(14, "connection closed");
        return call;
    }

    public GrpcCall Unary(string path, byte[] request, int timeoutMs)
    {
        var c = Start(path, request, null);
        if (!c.Done.WaitOne(timeoutMs)) c.Finish(4, "no answer from the game");
        return c;
    }

    GrpcCall Find(int id) { lock (calls) { GrpcCall c; calls.TryGetValue(id, out c); return c; } }

    void End(int id, int status, string message)
    {
        var c = Find(id);
        lock (calls) calls.Remove(id);
        if (c != null) c.Finish(status, message);
    }

    protected override void OnHeaders(int id, List<Header> headers, bool end)
    {
        int status = -1; string message = "", http = null;
        foreach (var h in headers)
        {
            if (h.Name == "grpc-status") int.TryParse(h.Value, out status);
            else if (h.Name == "grpc-message") message = Uri.UnescapeDataString(h.Value);
            else if (h.Name == ":status") http = h.Value;
        }
        if (status >= 0) End(id, status, message);
        else if (http != null && http != "200" && http[0] != '1') End(id, http == "401" ? 16 : 2, "HTTP " + http);
        else if (end) End(id, 2, "stream ended without a status");
    }

    protected override void OnData(int id, byte[] data, bool end)
    {
        var c = Find(id);
        if (c != null)
        {
            c.Pending = Join(c.Pending, data);
            byte[] m;
            while ((m = TakeMessage(ref c.Pending)) != null)
            {
                c.Last = m;
                if (c.OnMessage != null) c.OnMessage(m);
            }
        }
        if (end) End(id, 2, "stream ended without a status");
    }

    protected override void OnReset(int id, int code) { End(id, 14, "stream reset (" + code + ")"); }

    protected override void OnClosed(string why)
    {
        if (pinger != null) pinger.Dispose();
        List<GrpcCall> open;
        lock (calls) { open = new List<GrpcCall>(calls.Values); calls.Clear(); }
        foreach (var c in open) c.Finish(14, why);
    }
}
