// A new version that goes wrong: it spoils the settings and then never shows up. For tests/Updates.cs.
using System.IO;
using System.Threading;

[assembly: System.Reflection.AssemblyVersion("99.0.1")]

static class Broken
{
    static void Main()
    {
        File.WriteAllText(Path.Combine(System.AppDomain.CurrentDomain.BaseDirectory, "settings.json"), "{}");
        Thread.Sleep(Timeout.Infinite);
    }
}
