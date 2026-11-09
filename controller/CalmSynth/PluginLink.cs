using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace Lightspeed.CalmSynth;

/// <summary>
/// The plugin a CalmSynth package carries, in <c>clap\CalmSynth.clap</c>
/// beside the controller, is put where every CLAP host looks: a junction
/// named CalmSynth in the per-user CLAP folder the CLAP standard names on
/// Windows (<c>%LOCALAPPDATA%\Programs\Common\CLAP</c>), pointing at the
/// running install's <c>clap</c> folder. Hosts search that folder's
/// subfolders, so the user sets nothing up.
///
/// The junction follows whichever install the shell runs - an update, or
/// a rollback - so the plugin and the controller always speak the same
/// protocol. Moving it is safe while a host has the plugin loaded: the
/// host holds the file, not the junction, and the old install it holds is
/// kept out of every scan by the shell's sweep until the host lets go. A
/// host already running keeps what it loaded until it loads the plugin
/// again, which for most hosts is a restart.
///
/// A junction, not a symbolic link, because Windows lets any user make
/// one; a symbolic link needs Developer Mode or an administrator.
/// </summary>
internal static class PluginLink
{
    public const string FileName = "CalmSynth.clap";
    public const string FolderName = "clap";
    public const string LinkName = "CalmSynth";

    /// <summary>The per-user CLAP folder.</summary>
    public static string ClapFolder => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "Common", "CLAP");

    /// <summary>Points the junction at <paramref name="installDirectory"/>'s
    /// plugin, if it is an install under <paramref name="programsRoot"/>
    /// that carries one: a controller run from a build folder, as the
    /// tests are, leaves the junction alone. Returns what the user should
    /// hear when it could not be done, and null otherwise, including when
    /// there was nothing to do.</summary>
    public static string? Point(string programsRoot, string installDirectory, string clapFolder)
    {
        var root = Path.GetFullPath(programsRoot).TrimEnd('\\') + '\\';
        var install = Path.GetFullPath(installDirectory);
        if (!install.StartsWith(root, StringComparison.OrdinalIgnoreCase))
            return null;
        var target = Path.Combine(install, FolderName);
        if (!File.Exists(Path.Combine(target, FileName)))
            return null;
        var link = Path.Combine(clapFolder, LinkName);
        try
        {
            var existing = new DirectoryInfo(link);
            if (existing.Exists)
            {
                if (existing.LinkTarget is not { } pointsAt)
                    return $"CalmSynth's plugin was not put in the CLAP folder: {link} is a folder of its own.";
                if (string.Equals(Path.GetFullPath(pointsAt).TrimEnd('\\'), target, StringComparison.OrdinalIgnoreCase))
                    return null;
                // Removes the junction alone; what it pointed at is untouched.
                Directory.Delete(link);
            }
            else if (File.Exists(link))
                return $"CalmSynth's plugin was not put in the CLAP folder: {link} is a file.";
            Directory.CreateDirectory(clapFolder);
            CreateJunction(link, target);
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or Win32Exception)
        {
            return $"CalmSynth's plugin was not put in the CLAP folder: {e.Message}";
        }
    }

    /// <summary>Makes <paramref name="link"/> a junction to the folder
    /// <paramref name="target"/>: an empty folder with a mount-point
    /// reparse point, which is what <c>mklink /J</c> makes.</summary>
    public static void CreateJunction(string link, string target)
    {
        Directory.CreateDirectory(link);
        try
        {
            using var handle = CreateFileW(link, GenericWrite, 0, IntPtr.Zero, OpenExisting,
                FileFlagBackupSemantics | FileFlagOpenReparsePoint, IntPtr.Zero);
            if (handle.IsInvalid)
                throw new Win32Exception(Marshal.GetLastWin32Error());
            var buffer = MountPoint(target);
            if (!DeviceIoControl(handle, FsctlSetReparsePoint, buffer, buffer.Length, IntPtr.Zero, 0, out _, IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }
        catch
        {
            Directory.Delete(link);
            throw;
        }
    }

    /// <summary>REPARSE_DATA_BUFFER for a mount point: the NT path to
    /// follow, then the path to show, each null-terminated.</summary>
    private static byte[] MountPoint(string target)
    {
        var substitute = Encoding.Unicode.GetBytes(@"\??\" + target);
        var print = Encoding.Unicode.GetBytes(target);
        var pathBuffer = substitute.Length + 2 + print.Length + 2;
        using var stream = new MemoryStream();
        using var writer = new BinaryWriter(stream);
        writer.Write(IoReparseTagMountPoint);
        writer.Write((ushort)(8 + pathBuffer));
        writer.Write((ushort)0);
        writer.Write((ushort)0);
        writer.Write((ushort)substitute.Length);
        writer.Write((ushort)(substitute.Length + 2));
        writer.Write((ushort)print.Length);
        writer.Write(substitute);
        writer.Write((ushort)0);
        writer.Write(print);
        writer.Write((ushort)0);
        writer.Flush();
        return stream.ToArray();
    }

    private const uint GenericWrite = 0x40000000;
    private const uint OpenExisting = 3;
    private const uint FileFlagBackupSemantics = 0x02000000;
    private const uint FileFlagOpenReparsePoint = 0x00200000;
    private const uint FsctlSetReparsePoint = 0x000900A4;
    private const uint IoReparseTagMountPoint = 0xA0000003;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security,
        uint disposition, uint flags, IntPtr template);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool DeviceIoControl(SafeFileHandle device, uint code, byte[] input, int inputSize,
        IntPtr output, int outputSize, out int returned, IntPtr overlapped);
}
