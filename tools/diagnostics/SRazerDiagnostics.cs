using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

internal static class SRazerDiagnostics
{
    private static readonly JavaScriptSerializer Json = new JavaScriptSerializer { MaxJsonLength = 16384 };

    private static int Main(string[] args)
    {
        try
        {
            if (args.Length != 2) throw new ArgumentException("Usage: diagnostics apo <file>");
            var path = Path.GetFullPath(args[1]);
            if (args[0] == "apo") InspectApo(path);
            else throw new ArgumentException("Unknown operation.");
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error.Message);
            return 1;
        }
    }

    private static void InspectApo(string path)
    {
        string digest;
        using (var stream = File.OpenRead(path))
        using (var sha = SHA256.Create())
        using (var pe = new BinaryReader(stream))
        {
            if (stream.Length < 64 || pe.ReadUInt16() != 0x5a4d)
                throw new InvalidDataException("Expected a Windows PE file.");
            stream.Position = 0x3c;
            uint offset = pe.ReadUInt32();
            if (offset > stream.Length - 24) throw new InvalidDataException("Invalid PE offset.");
            stream.Position = offset;
            if (pe.ReadUInt32() != 0x4550 || pe.ReadUInt16() != 0x8664)
                throw new InvalidDataException("Expected an AMD64 PE file.");
            stream.Position = offset + 22;
            if ((pe.ReadUInt16() & 0x2000) == 0) throw new InvalidDataException("Expected a DLL.");
            stream.Position = 0;
            digest = BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "").ToLowerInvariant();
        }

        var start = new ProcessStartInfo("objdump", "-p -- " + Quote(path))
        {
            UseShellExecute = false,
            RedirectStandardOutput = true,
        };
        using (var dump = Process.Start(start))
        {
            var imports = new List<string>();
            bool factory = false;
            for (string line; (line = dump.StandardOutput.ReadLine()) != null;)
            {
                var import = Regex.Match(line, @"^\s*DLL Name:\s*(.+)$");
                if (import.Success) imports.Add(import.Groups[1].Value.Trim());
                if (line.TrimEnd().EndsWith(" DllGetClassObject", StringComparison.Ordinal)) factory = true;
            }
            dump.WaitForExit();
            if (dump.ExitCode != 0) throw new InvalidDataException("Could not inspect the PE import table.");
            Console.WriteLine(Json.Serialize(new { architecture = "AMD64", sha256 = digest, classFactory = factory, imports }));
        }
    }

    private static string Quote(string path)
    {
        // ProcessStartInfo on Mono parses Windows-style escaped arguments without a shell.
        var output = new StringBuilder("\"");
        foreach (var ch in path)
        {
            if (ch == '\\' || ch == '"') output.Append('\\');
            output.Append(ch);
        }
        return output.Append('"').ToString();
    }
}
