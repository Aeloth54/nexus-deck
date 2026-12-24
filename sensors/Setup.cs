// Installing and removing the service, as administrator. The result is the exit code.
//
// The files go to Program Files\Nexus Deck Sensors (writable only by administrators): the service
// runs as LocalSystem, so it must never start from a user's folder.
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Security.Principal;
using System.ServiceProcess;
using System.Threading;
using Microsoft.Win32;

namespace NexusSensors
{
    internal static class Setup
    {
        public const int ExitOk = 0;
        public const int ExitOther = 1;
        public const int ExitNotAdmin = 2;
        public const int ExitDriver = 3;
        public const int ExitCopy = 4;
        public const int ExitService = 5;
        public const int ExitStart = 6;
        public const int ExitUsage = 64;

        private const string DisplayName = "Nexus Deck Sensors";
        private const string Description = "Reads temperatures and fan speeds for Nexus Deck (LibreHardwareMonitor).";

        private static string Target =>
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "Nexus Deck Sensors");

        private static string Here => AppDomain.CurrentDomain.BaseDirectory;

        private static bool IsAdmin()
        {
            using (WindowsIdentity id = WindowsIdentity.GetCurrent())
                return new WindowsPrincipal(id).IsInRole(WindowsBuiltInRole.Administrator);
        }

        public static int Install()
        {
            if (!IsAdmin()) return ExitNotAdmin;
            StopService();

            // PawnIO driver: without it, no CPU temperatures nor motherboard fans. It must be
            // installed first, from its site: from here no other programs are started as
            // administrator.
            if (!DriverInstalled()) return ExitDriver;

            string exe = Path.Combine(Target, "NexusSensors.exe");
            try
            {
                if (!SamePath(Here, Target))
                {
                    Directory.CreateDirectory(Target);
                    foreach (string old in Directory.GetFiles(Target)) File.Delete(old);
                    CopyKnown();
                }
            }
            catch (Exception)
            {
                return ExitCopy;
            }

            string bin = "\\\"" + exe + "\\\" --service";
            int rc = ServiceExists()
                ? Sc($"config {Program.ServiceName} binPath= \"{bin}\" start= auto DisplayName= \"{DisplayName}\"")
                : Sc($"create {Program.ServiceName} binPath= \"{bin}\" start= auto obj= LocalSystem DisplayName= \"{DisplayName}\"");
            if (rc != 0) return ExitService;
            Sc($"description {Program.ServiceName} \"{Description}\"");
            Sc($"failure {Program.ServiceName} reset= 86400 actions= restart/60000/restart/60000/restart/300000");

            try
            {
                using (var sc = new ServiceController(Program.ServiceName))
                {
                    sc.Start();
                    sc.WaitForStatus(ServiceControllerStatus.Running, TimeSpan.FromSeconds(30));
                }
            }
            catch (Exception)
            {
                return ExitStart;
            }
            return ExitOk;
        }

        public static int Uninstall()
        {
            if (!IsAdmin()) return ExitNotAdmin;
            StopService();
            if (ServiceExists() && Sc($"delete {Program.ServiceName}") != 0) return ExitService;
            if (!Directory.Exists(Target)) return ExitOk;
            // The PawnIO driver stays: other programs may need it (it can be removed from Installed
            // apps).
            try
            {
                if (SamePath(Here, Target))
                {
                    // A running file can't delete itself: cmd takes care of it shortly after.
                    Run(Path.Combine(Environment.SystemDirectory, "cmd.exe"),
                        $"/c ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{Target}\"", 0);
                }
                else
                {
                    Directory.Delete(Target, true);
                }
            }
            catch (Exception)
            {
                return ExitCopy;
            }
            return ExitOk;
        }

        /// Anyone can write to the source folder: only this version's files are copied, checked
        /// while nobody can change them any more.
        private static void CopyKnown()
        {
            // The program itself: held from here on, nobody can change, rename or replace it.
            string own = Process.GetCurrentProcess().MainModule.FileName;
            using (var me = File.Open(own, FileMode.Open, FileAccess.Read, FileShare.Read))
            using (var copy = File.Create(Path.Combine(Target, "NexusSensors.exe")))
                me.CopyTo(copy);
            foreach (var one in Known.Files)
                using (var from = File.Open(Path.Combine(Here, one.Key), FileMode.Open, FileAccess.Read, FileShare.Read))
                {
                    using (var sha = SHA256.Create())
                        if (!BitConverter.ToString(sha.ComputeHash(from)).Replace("-", "").Equals(one.Value, StringComparison.OrdinalIgnoreCase))
                            throw new InvalidDataException(one.Key);
                    from.Position = 0;
                    using (var to = File.Create(Path.Combine(Target, one.Key))) from.CopyTo(to);
                }
        }

        /// As in SensorReader, which however loads the libraries: here they aren't checked yet.
        private static bool DriverInstalled()
        {
            using (RegistryKey k = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO"))
                return k != null;
        }

        private static bool ServiceExists() =>
            ServiceController.GetServices().Any(s => s.ServiceName.Equals(Program.ServiceName, StringComparison.OrdinalIgnoreCase));

        private static void StopService()
        {
            if (!ServiceExists()) return;
            try
            {
                using (var sc = new ServiceController(Program.ServiceName))
                {
                    if (sc.Status != ServiceControllerStatus.Stopped && sc.Status != ServiceControllerStatus.StopPending)
                        sc.Stop();
                    sc.WaitForStatus(ServiceControllerStatus.Stopped, TimeSpan.FromSeconds(20));
                }
            }
            catch (Exception) { }
            // If something from the Program Files folder is still running, the files can't be
            // replaced.
            foreach (Process p in Process.GetProcessesByName("NexusSensors"))
            {
                try
                {
                    if (p.Id != Process.GetCurrentProcess().Id && SamePath(Path.GetDirectoryName(p.MainModule.FileName), Target))
                    {
                        p.Kill();
                        p.WaitForExit(5000);
                    }
                }
                catch (Exception) { }
                finally { p.Dispose(); }
            }
            Thread.Sleep(300);
        }

        private static bool SamePath(string a, string b) =>
            string.Equals(Path.GetFullPath(a).TrimEnd('\\'), Path.GetFullPath(b).TrimEnd('\\'), StringComparison.OrdinalIgnoreCase);

        private static int Sc(string args) => Run(Path.Combine(Environment.SystemDirectory, "sc.exe"), args, 30000);

        private static int Run(string file, string args, int waitMs)
        {
            var psi = new ProcessStartInfo(file, args)
            {
                UseShellExecute = false,
                CreateNoWindow = true,
                WindowStyle = ProcessWindowStyle.Hidden,
                WorkingDirectory = Environment.SystemDirectory,
            };
            using (Process p = Process.Start(psi))
            {
                if (waitMs <= 0) return 0;
                if (!p.WaitForExit(waitMs))
                {
                    try { p.Kill(); } catch (Exception) { }
                    return -1;
                }
                return p.ExitCode;
            }
        }
    }
}
