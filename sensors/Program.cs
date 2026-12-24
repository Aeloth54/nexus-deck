// Nexus Deck Sensors: reads temperatures and fans with LibreHardwareMonitor and passes them to
// Nexus Deck on a read-only named pipe. It runs as a Windows service (LocalSystem), because the
// sensors of CPU and motherboard can only be read with system permissions (PawnIO driver).
// See README.md.
//
//   NexusSensors.exe --install     (as administrator) copy to Program Files and service
//   NexusSensors.exe --uninstall   (as administrator) removes service and files
//   NexusSensors.exe --service     started by Windows as a service
//   NexusSensors.exe --dump        (as administrator) writes a reading to stdout, for testing
using System;
using System.ServiceProcess;
using System.Text;

namespace NexusSensors
{
    internal static class Program
    {
        public const int Version = 2;                       // read by crates/nexus-extras
        public const string ServiceName = "NexusDeckSensors";
        public const string PipeName = "NexusDeckSensors";  // \\.\pipe\NexusDeckSensors

        private static int Main(string[] args)
        {
            string mode = args.Length > 0 ? args[0].ToLowerInvariant() : "";
            try
            {
                switch (mode)
                {
                    case "--service":
                        ServiceBase.Run(new SensorService());
                        return 0;
                    case "--install":
                        return Setup.Install();
                    case "--uninstall":
                        return Setup.Uninstall();
                    case "--dump":
                        using (var reader = new SensorReader())
                        {
                            byte[] b = Encoding.UTF8.GetBytes(reader.Read());
                            using (var o = Console.OpenStandardOutput()) o.Write(b, 0, b.Length);
                        }
                        return 0;
                    default:
                        return Setup.ExitUsage;
                }
            }
            catch (Exception)
            {
                // No log files: as administrator it writes only to Program Files (see Setup).
                return Setup.ExitOther;
            }
        }
    }

    internal sealed class SensorService : ServiceBase
    {
        private PipeServer _server;

        public SensorService()
        {
            ServiceName = Program.ServiceName;
            CanStop = true;
            CanShutdown = true;
        }

        protected override void OnStart(string[] args)
        {
            _server = new PipeServer(new SensorReader());
            _server.Start();
        }

        protected override void OnStop() => _server?.Stop();

        protected override void OnShutdown() => _server?.Stop();
    }
}
