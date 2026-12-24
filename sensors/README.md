# Sensors

A small Windows service that reads **temperatures and fan speeds** for Nexus, using
[LibreHardwareMonitorLib](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) and the signed
[PawnIO](https://pawnio.eu/) driver. CPU and motherboard sensors need system permissions, so this runs as a service
(LocalSystem) while Nexus runs as a normal user. Nexus works without it, but does not show those values.

## Install

1. Install PawnIO from its website.
2. Build:

   ```
   cd sensors
   dotnet build -c Release -o out
   ```

3. From an administrator terminal: `out\NexusSensors.exe --install`.

It copies the files to `C:\Program Files\Nexus Deck Sensors` and registers the `NexusDeckSensors` service. The hashes of
the libraries are written into the program at build time: if a file differs, the installation stops. The result is the
exit code (0 = done, the others are in `Setup.cs`).

`--uninstall` removes the service and the folder; PawnIO stays, because other programs may use it. `--dump` prints one
reading, to see what the PC exposes.

## How it works

Nexus opens the named pipe `\\.\pipe\NexusDeckSensors` and receives one reading as JSON. The pipe is **one-way**: the
service never reads anything from the client. It uses .NET Framework 4.7.2, part of Windows 10 and 11.
