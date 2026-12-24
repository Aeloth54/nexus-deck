// Reading the sensors (LibreHardwareMonitor) and the pipe Nexus Deck reads them from.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.IO.Pipes;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Threading;
using LibreHardwareMonitor.Hardware;
using Microsoft.Win32;

namespace NexusSensors
{
    /// <summary> Reads the sensors on a thread of its own, once a second, as long as someone asks
    /// (after a minute without requests it closes LibreHardwareMonitor). Whoever asks gets the
    /// latest reading at once: the pipe is never held while the sensors are being updated.
    /// </summary>
    internal sealed class SensorReader : IDisposable
    {
        private const int EveryMs = 1000;
        private const int IdleCloseS = 60;
        private const int FirstWaitMs = 8000;   // first request: wait for the second reading
        private readonly object _lock = new object();
        private readonly ManualResetEvent _ready = new ManualResetEvent(false);
        private readonly AutoResetEvent _wake = new AutoResetEvent(false);
        private Computer _pc;
        private Thread _thread;
        private DateTime _asked = DateTime.MinValue;
        private string _json;
        private string _error = "";
        private volatile bool _disposed;

        /// <summary>The latest reading in JSON (at the first request it waits for one).</summary>
        public string Read()
        {
            lock (_lock)
            {
                _asked = DateTime.UtcNow;
                if (_thread == null || !_thread.IsAlive)
                {
                    _thread = new Thread(Loop) { IsBackground = true, Name = "sensors" };
                    _thread.Start();
                }
            }
            _wake.Set();
            _ready.WaitOne(FirstWaitMs);
            lock (_lock) return _json ?? Json();
        }

        private void Loop()
        {
            int updates = 0;
            while (!_disposed)
            {
                bool idle;
                lock (_lock) idle = (DateTime.UtcNow - _asked).TotalSeconds > IdleCloseS;
                if (idle)
                {
                    lock (_lock) { ClosePc(); _json = null; }
                    _ready.Reset();
                    updates = 0;
                    _wake.WaitOne();                     // until the next request
                    continue;
                }
                try
                {
                    if (_pc == null)
                    {
                        var pc = new Computer
                        {
                            IsCpuEnabled = true,
                            IsGpuEnabled = true,
                            IsMotherboardEnabled = true,
                            IsControllerEnabled = true,
                            IsStorageEnabled = true,
                        };
                        pc.Open();
                        lock (_lock) { _pc = pc; _error = ""; }
                    }
                    foreach (IHardware hw in _pc.Hardware) Update(hw);
                    updates++;
                    string json;
                    lock (_lock) json = Json();
                    // The first reading of some CPUs (AMD Tctl) is 0: it's published from the
                    // second one.
                    if (updates >= 2 || _json != null)
                    {
                        lock (_lock) _json = json;
                        _ready.Set();
                    }
                }
                catch (Exception e)
                {
                    lock (_lock) { _error = e.Message; ClosePc(); _json = Json(); }
                    _ready.Set();
                    updates = 0;
                    Thread.Sleep(5000);
                }
                Thread.Sleep(EveryMs);
            }
        }

        private static void Update(IHardware hw)
        {
            try { hw.Update(); } catch (Exception) { /* a component that doesn't answer doesn't stop the others */ }
            foreach (IHardware sub in hw.SubHardware) Update(sub);
        }

        private void ClosePc()
        {
            try { _pc?.Close(); } catch (Exception) { }
            _pc = null;
        }

        public void Dispose()
        {
            _disposed = true;
            _wake.Set();
            lock (_lock) ClosePc();
        }

        public static bool DriverInstalled()
        {
            using (RegistryKey k = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO"))
                return k != null;
        }

        private string Json()
        {
            var sb = new StringBuilder(4096);
            sb.Append("{\"v\":").Append(Program.Version)
              .Append(",\"driver\":").Append(DriverInstalled() ? "true" : "false")
              .Append(",\"error\":").Append(Str(_error))
              .Append(",\"sensors\":[");
            bool first = true;
            if (_pc != null)
            {
                foreach (IHardware hw in _pc.Hardware) Add(sb, hw, ref first);
            }
            sb.Append("]}");
            return sb.ToString();
        }

        private static void Add(StringBuilder sb, IHardware hw, ref bool first)
        {
            foreach (ISensor s in hw.Sensors)
            {
                if (s.SensorType != SensorType.Temperature && s.SensorType != SensorType.Fan
                    && s.SensorType != SensorType.Control) continue;
                float? v = s.Value;
                if (!v.HasValue || float.IsNaN(v.Value) || float.IsInfinity(v.Value)) continue;
                if (!first) sb.Append(',');
                first = false;
                sb.Append("{\"id\":").Append(Str(s.Identifier.ToString()))
                  .Append(",\"hw\":").Append(Str(hw.HardwareType.ToString()))
                  .Append(",\"hwName\":").Append(Str(hw.Name))
                  .Append(",\"name\":").Append(Str(s.Name))
                  .Append(",\"type\":").Append(Str(s.SensorType.ToString()))
                  .Append(",\"value\":").Append(Math.Round(v.Value, 1).ToString(CultureInfo.InvariantCulture))
                  .Append('}');
            }
            foreach (IHardware sub in hw.SubHardware) Add(sb, sub, ref first);
        }

        internal static string Str(string s)
        {
            var sb = new StringBuilder((s?.Length ?? 0) + 2);
            sb.Append('"');
            foreach (char c in s ?? "")
            {
                switch (c)
                {
                    case '"': sb.Append("\\\""); break;
                    case '\\': sb.Append("\\\\"); break;
                    default:
                        if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                        else sb.Append(c);
                        break;
                }
            }
            return sb.Append('"').ToString();
        }
    }

    /// <summary> \\.\pipe\NexusDeckSensors: whoever connects gets one reading in JSON and the pipe
    /// closes. Outbound only: the service reads nothing from whoever connects. All users of the PC
    /// can read (they are temperatures), only the system and administrators can create the pipe.
    /// </summary>
    internal sealed class PipeServer
    {
        private readonly SensorReader _reader;
        private volatile bool _stop;
        private Thread _thread;
        private NamedPipeServerStream _pipe;

        public PipeServer(SensorReader reader) { _reader = reader; }

        public void Start()
        {
            _thread = new Thread(Loop) { IsBackground = true, Name = "pipe" };
            _thread.Start();
        }

        public void Stop()
        {
            _stop = true;
            try { _pipe?.Dispose(); } catch (Exception) { }
            _reader.Dispose();
        }

        private static PipeSecurity Security()
        {
            var sec = new PipeSecurity();
            sec.AddAccessRule(new PipeAccessRule(new SecurityIdentifier(WellKnownSidType.LocalSystemSid, null),
                PipeAccessRights.FullControl, AccessControlType.Allow));
            sec.AddAccessRule(new PipeAccessRule(new SecurityIdentifier(WellKnownSidType.BuiltinAdministratorsSid, null),
                PipeAccessRights.FullControl, AccessControlType.Allow));
            sec.AddAccessRule(new PipeAccessRule(new SecurityIdentifier(WellKnownSidType.AuthenticatedUserSid, null),
                PipeAccessRights.Read | PipeAccessRights.Synchronize, AccessControlType.Allow));
            return sec;
        }

        private void Loop()
        {
            // Several instances of the pipe: while one answers, the next is already listening.
            while (!_stop)
            {
                NamedPipeServerStream pipe = null;
                try
                {
                    pipe = new NamedPipeServerStream(Program.PipeName, PipeDirection.Out,
                        NamedPipeServerStream.MaxAllowedServerInstances, PipeTransmissionMode.Byte,
                        PipeOptions.None, 0, 0, Security());
                    _pipe = pipe;
                    pipe.WaitForConnection();
                }
                catch (Exception)
                {
                    try { pipe?.Dispose(); } catch (Exception) { }
                    if (!_stop) Thread.Sleep(2000);   // broken pipe or name taken: try again
                    continue;
                }
                NamedPipeServerStream client = pipe;
                ThreadPool.QueueUserWorkItem(_ => Answer(client));
            }
        }

        private void Answer(NamedPipeServerStream pipe)
        {
            try
            {
                byte[] b = Encoding.UTF8.GetBytes(_reader.Read());
                pipe.Write(b, 0, b.Length);
                pipe.Flush();
                pipe.WaitForPipeDrain();
            }
            catch (Exception) { /* whoever asked has left */ }
            finally
            {
                // Only closed, no Disconnect(): this way the reader gets the normal end of the data
                // (Disconnect gives it ERROR_PIPE_NOT_CONNECTED, which Python treats as an error).
                pipe.Dispose();
            }
        }
    }
}
