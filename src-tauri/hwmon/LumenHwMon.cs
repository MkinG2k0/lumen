using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net.Sockets;
using System.Reflection;
using System.Security.Principal;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using LibreHardwareMonitor.Hardware;

namespace LumenHwMon
{
    internal sealed class UpdateVisitor : IVisitor
    {
        public void VisitComputer(IComputer computer)
        {
            computer.Traverse(this);
        }

        public void VisitHardware(IHardware hardware)
        {
            hardware.Update();
            foreach (IHardware sub in hardware.SubHardware)
            {
                sub.Accept(this);
            }
        }

        public void VisitSensor(ISensor sensor) { }

        public void VisitParameter(IParameter parameter) { }
    }

    internal static class Program
    {
        private static readonly object SyncLock = new object();
        private static readonly Dictionary<string, IControl> Controls = new Dictionary<string, IControl>(StringComparer.OrdinalIgnoreCase);
        private static readonly HashSet<string> TouchedControls = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        private static Computer _computer;
        private static StreamWriter _writer;
        private static JavaScriptSerializer _serializer;
        private static string _lastControlError;
        private static volatile bool _running = true;
        private static int _intervalMs = 1000;
        private static readonly AutoResetEvent PollSignal = new AutoResetEvent(false);

        private static int Main(string[] args)
        {
            int port = 0;
            string token = "";
            int parentPid = 0;

            for (int i = 0; i < args.Length; i++)
            {
                string arg = args[i];
                if (arg == "--port" && i + 1 < args.Length)
                {
                    int.TryParse(args[++i], NumberStyles.Integer, CultureInfo.InvariantCulture, out port);
                }
                else if (arg == "--token" && i + 1 < args.Length)
                {
                    token = args[++i];
                }
                else if (arg == "--parent-pid" && i + 1 < args.Length)
                {
                    int.TryParse(args[++i], NumberStyles.Integer, CultureInfo.InvariantCulture, out parentPid);
                }
                else if (arg == "--interval" && i + 1 < args.Length)
                {
                    int ms;
                    if (int.TryParse(args[++i], NumberStyles.Integer, CultureInfo.InvariantCulture, out ms))
                    {
                        _intervalMs = Math.Max(250, Math.Min(10000, ms));
                    }
                }
            }

            if (port <= 0 || string.IsNullOrEmpty(token))
            {
                return 2;
            }

            AppDomain.CurrentDomain.ProcessExit += (s, e) => ShutdownSafety();

            TcpClient client = null;
            StreamReader reader = null;

            try
            {
                client = new TcpClient();
                client.NoDelay = true;
                client.Connect("127.0.0.1", port);
                NetworkStream stream = client.GetStream();
                _writer = new StreamWriter(stream, new UTF8Encoding(false)) { AutoFlush = true };
                reader = new StreamReader(stream, new UTF8Encoding(false));
                _serializer = new JavaScriptSerializer { MaxJsonLength = 16 * 1024 * 1024 };

                var hello = new Dictionary<string, object>
                {
                    { "type", "hello" },
                    { "token", token },
                    { "elevated", IsElevated() },
                    { "pid", Process.GetCurrentProcess().Id }
                };
                lock (SyncLock)
                {
                    _writer.WriteLine(_serializer.Serialize(hello));
                }

                OpenComputerLocked();
                if (IsElevated() && !IsRing0Open())
                {
                    Thread.Sleep(300);
                    ReopenComputerLocked();
                }

                if (parentPid > 0)
                {
                    Thread watchThread = new Thread(() => WatchParent(parentPid))
                    {
                        IsBackground = true
                    };
                    watchThread.Start();
                }

                Thread cmdThread = new Thread(() => ReadCommands(reader))
                {
                    IsBackground = true
                };
                cmdThread.Start();

                var visitor = new UpdateVisitor();
                bool wasRing0Open = IsRing0Open();
                bool retriedAfterDrop = false;

                while (_running)
                {
                    Dictionary<string, object> snapshot = null;
                    try
                    {
                        lock (SyncLock)
                        {
                            if (!_running || _computer == null) break;
                            bool nowRing0Open = IsRing0Open();
                            if (IsElevated() && wasRing0Open && !nowRing0Open && !retriedAfterDrop)
                            {
                                retriedAfterDrop = true;
                                ReopenComputerLocked();
                            }
                            wasRing0Open = IsRing0Open();

                            _computer.Accept(visitor);
                            snapshot = BuildSnapshot(_computer);
                            _writer.WriteLine(_serializer.Serialize(snapshot));
                        }
                    }
                    catch (IOException)
                    {
                        _running = false;
                        break;
                    }
                    catch (ObjectDisposedException)
                    {
                        _running = false;
                        break;
                    }
                    catch (Exception ex)
                    {
                        SendErrorLocked(ex.Message);
                    }

                    PollSignal.WaitOne(_intervalMs);
                }
            }
            catch
            {
                return 1;
            }
            finally
            {
                _running = false;
                ShutdownSafety();
                try { if (reader != null) reader.Dispose(); } catch { }
                try { if (_writer != null) _writer.Dispose(); } catch { }
                try { if (client != null) client.Close(); } catch { }
            }

            return 0;
        }

        private static void OpenComputerLocked()
        {
            _computer = new Computer
            {
                IsCpuEnabled = true,
                IsGpuEnabled = true,
                IsMemoryEnabled = true,
                IsMotherboardEnabled = true,
                IsControllerEnabled = true,
                IsStorageEnabled = true,
                IsNetworkEnabled = true,
                IsPsuEnabled = true
            };
            _computer.Open();
        }

        private static void ReopenComputerLocked()
        {
            _lastControlError = null;
            try { ResetTouchedControlsLocked(); } catch { }
            try
            {
                if (_computer != null)
                {
                    _computer.Close();
                    _computer = null;
                }
            }
            catch { }
            Thread.Sleep(250);
            OpenComputerLocked();
        }

        private static void SendErrorLocked(string message)
        {
            if (_writer == null || _serializer == null) return;
            try
            {
                var err = new Dictionary<string, object>
                {
                    { "type", "error" },
                    { "message", message }
                };
                _writer.WriteLine(_serializer.Serialize(err));
            }
            catch
            {
                _running = false;
            }
        }

        private static void WatchParent(int parentPid)
        {
            try
            {
                Process parent = Process.GetProcessById(parentPid);
                parent.WaitForExit();
            }
            catch
            {
                // Parent already exited or inaccessible
            }
            _running = false;
            PollSignal.Set();
        }

        private static void ReadCommands(StreamReader reader)
        {
            try
            {
                while (_running)
                {
                    string line = reader.ReadLine();
                    if (line == null)
                    {
                        _running = false;
                        PollSignal.Set();
                        break;
                    }
                    if (string.IsNullOrWhiteSpace(line)) continue;

                    Dictionary<string, object> msg = _serializer.Deserialize<Dictionary<string, object>>(line);
                    if (msg == null || !msg.ContainsKey("cmd")) continue;
                    string cmd = Convert.ToString(msg["cmd"], CultureInfo.InvariantCulture);

                    if (cmd == "quit")
                    {
                        _running = false;
                        PollSignal.Set();
                        break;
                    }
                    if (cmd == "poll_now")
                    {
                        PollSignal.Set();
                        continue;
                    }
                    if (cmd == "reopen")
                    {
                        lock (SyncLock)
                        {
                            ReopenComputerLocked();
                        }
                        PollSignal.Set();
                        continue;
                    }
                    if (cmd == "set_interval" && msg.ContainsKey("ms"))
                    {
                        int ms = Convert.ToInt32(msg["ms"], CultureInfo.InvariantCulture);
                        _intervalMs = Math.Max(250, Math.Min(10000, ms));
                        PollSignal.Set();
                        continue;
                    }
                    if (cmd == "set_control" && msg.ContainsKey("id") && msg.ContainsKey("percent"))
                    {
                        string id = Convert.ToString(msg["id"], CultureInfo.InvariantCulture);
                        float pct = Convert.ToSingle(msg["percent"], CultureInfo.InvariantCulture);
                        if (float.IsNaN(pct) || float.IsInfinity(pct)) continue;
                        lock (SyncLock)
                        {
                            string normId = NormalizeLpcIdentifier(id);
                            IControl ctrl;
                            if (TryResolveControlLocked(id, normId, out ctrl))
                            {
                                try
                                {
                                    float clamped = Math.Max(ctrl.MinSoftwareValue, Math.Min(ctrl.MaxSoftwareValue, pct));
                                    ctrl.SetSoftware(clamped);
                                    TouchedControls.Add(normId ?? id);
                                    _lastControlError = null;
                                }
                                catch (Exception ex)
                                {
                                    _lastControlError = "Ошибка PWM (" + id + "): " + ex.Message;
                                    SendErrorLocked(_lastControlError);
                                }
                            }
                            else
                            {
                                bool r0 = IsRing0Open();
                                if (!r0)
                                {
                                    string r0Status = GetRing0Status();
                                    _lastControlError = "Драйвер Ring0 не открыт (контролов: " + Controls.Count + ")" +
                                        (string.IsNullOrEmpty(r0Status) ? "" : " — " + r0Status);
                                }
                                else
                                {
                                    _lastControlError = "Канал PWM не найден в драйвере: " + (id ?? "") +
                                        " (найдено каналов: " + Controls.Count + ")";
                                }
                                SendErrorLocked(_lastControlError);
                            }
                        }
                        continue;
                    }
                    if (cmd == "reset_control" && msg.ContainsKey("id"))
                    {
                        string id = Convert.ToString(msg["id"], CultureInfo.InvariantCulture);
                        lock (SyncLock)
                        {
                            string normId = NormalizeLpcIdentifier(id);
                            IControl ctrl;
                            if (TryResolveControlLocked(id, normId, out ctrl))
                            {
                                try { ctrl.SetDefault(); } catch { }
                                if (id != null) TouchedControls.Remove(id);
                                if (normId != null) TouchedControls.Remove(normId);
                            }
                        }
                        continue;
                    }
                    if (cmd == "reset_all")
                    {
                        lock (SyncLock)
                        {
                            ResetTouchedControlsLocked();
                        }
                        continue;
                    }
                    if (cmd == "reset_minmax")
                    {
                        lock (SyncLock)
                        {
                            if (_computer != null)
                            {
                                ResetMinMaxLocked(_computer.Hardware);
                            }
                        }
                        PollSignal.Set();
                        continue;
                    }
                }
            }
            catch
            {
                _running = false;
                PollSignal.Set();
            }
        }

        private static void ResetMinMaxLocked(IEnumerable<IHardware> hardwareList)
        {
            foreach (IHardware hw in hardwareList)
            {
                foreach (ISensor sensor in hw.Sensors)
                {
                    sensor.ResetMin();
                    sensor.ResetMax();
                }
                if (hw.SubHardware != null && hw.SubHardware.Length > 0)
                {
                    ResetMinMaxLocked(hw.SubHardware);
                }
            }
        }

        private static void ResetTouchedControlsLocked()
        {
            foreach (string id in TouchedControls)
            {
                IControl ctrl;
                if (Controls.TryGetValue(id, out ctrl) && ctrl != null)
                {
                    try { ctrl.SetDefault(); } catch { }
                }
            }
            TouchedControls.Clear();
        }

        private static void ShutdownSafety()
        {
            lock (SyncLock)
            {
                try { ResetTouchedControlsLocked(); } catch { }
                try
                {
                    if (_computer != null)
                    {
                        _computer.Close();
                        _computer = null;
                    }
                }
                catch { }
            }
        }

        private static Dictionary<string, object> BuildSnapshot(IComputer computer)
        {
            Controls.Clear();
            var hardwareOut = new List<Dictionary<string, object>>();
            foreach (IHardware hw in computer.Hardware)
            {
                CollectHardware(hw, null, hardwareOut);
            }

            long ts = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            bool ring0Open = IsRing0Open();
            string ring0Status = ring0Open ? null : GetRing0Status();
            string driverStatus = !string.IsNullOrEmpty(ring0Status) ? ring0Status : _lastControlError;

            return new Dictionary<string, object>
            {
                { "type", "snapshot" },
                { "ts", ts },
                { "elevated", IsElevated() },
                { "ring0Open", ring0Open },
                { "driverStatus", driverStatus },
                { "hardware", hardwareOut }
            };
        }

        private static string NormalizeLpcIdentifier(string id)
        {
            if (string.IsNullOrEmpty(id)) return id;
            if (!id.StartsWith("/lpc/", StringComparison.OrdinalIgnoreCase)) return id;
            string[] parts = id.Split(new[] { '/' }, StringSplitOptions.RemoveEmptyEntries);
            // FanControl's LHMSensor.RemoveZeroIndexedLPCIdentifiers strips "/0" after "/lpc/<chip>"
            if (parts.Length >= 3 &&
                string.Equals(parts[0], "lpc", StringComparison.OrdinalIgnoreCase) &&
                parts[2] == "0")
            {
                var kept = new List<string>(parts.Length - 1);
                for (int i = 0; i < parts.Length; i++)
                {
                    if (i == 2) continue;
                    kept.Add(parts[i]);
                }
                return "/" + string.Join("/", kept.ToArray());
            }
            return id;
        }

        private static bool TryResolveControlLocked(string rawId, string normId, out IControl ctrl)
        {
            ctrl = null;
            if (!string.IsNullOrEmpty(rawId) && Controls.TryGetValue(rawId, out ctrl) && ctrl != null)
            {
                return true;
            }
            if (!string.IsNullOrEmpty(normId) && Controls.TryGetValue(normId, out ctrl) && ctrl != null)
            {
                return true;
            }
            return false;
        }

        private static void CollectHardware(IHardware hw, string parentId, List<Dictionary<string, object>> list)
        {
            string rawHwId = hw.Identifier != null ? hw.Identifier.ToString() : hw.Name;
            string hwId = NormalizeLpcIdentifier(rawHwId);
            var sensorsOut = new List<Dictionary<string, object>>();

            foreach (ISensor sensor in hw.Sensors)
            {
                string rawSid = sensor.Identifier != null ? sensor.Identifier.ToString() : (rawHwId + "/" + sensor.SensorType + "/" + sensor.Index);
                string sid = NormalizeLpcIdentifier(rawSid);
                IControl ctrl = sensor.Control;
                bool hasControl = ctrl != null;
                string controlId = null;
                double? controlMin = null;
                double? controlMax = null;
                string controlMode = null;
                double? softwareValue = null;

                if (ctrl != null)
                {
                    string rawControlId = ctrl.Identifier != null ? ctrl.Identifier.ToString() : rawSid;
                    controlId = NormalizeLpcIdentifier(rawControlId);
                    Controls[controlId] = ctrl;
                    Controls[rawControlId] = ctrl;
                    Controls[sid] = ctrl;
                    Controls[rawSid] = ctrl;
                    controlMin = CleanFloat(ctrl.MinSoftwareValue);
                    controlMax = CleanFloat(ctrl.MaxSoftwareValue);
                    controlMode = ctrl.ControlMode.ToString();
                    softwareValue = CleanFloat(ctrl.SoftwareValue);
                }

                sensorsOut.Add(new Dictionary<string, object>
                {
                    { "id", sid },
                    { "name", sensor.Name ?? "" },
                    { "sensorType", sensor.SensorType.ToString() },
                    { "index", sensor.Index },
                    { "defaultHidden", sensor.IsDefaultHidden },
                    { "value", CleanFloat(sensor.Value) },
                    { "min", CleanFloat(sensor.Min) },
                    { "max", CleanFloat(sensor.Max) },
                    { "hasControl", hasControl },
                    { "controlId", controlId },
                    { "controlMin", controlMin },
                    { "controlMax", controlMax },
                    { "controlMode", controlMode },
                    { "softwareValue", softwareValue }
                });
            }

            list.Add(new Dictionary<string, object>
            {
                { "id", hwId },
                { "parentId", parentId },
                { "name", hw.Name ?? "" },
                { "hardwareType", hw.HardwareType.ToString() },
                { "sensors", sensorsOut }
            });

            if (hw.SubHardware != null)
            {
                foreach (IHardware sub in hw.SubHardware)
                {
                    CollectHardware(sub, hwId, list);
                }
            }
        }

        private static bool IsRing0Open()
        {
            try
            {
                Type ring0 = typeof(Computer).Assembly.GetType("LibreHardwareMonitor.Hardware.Ring0");
                if (ring0 == null) return false;
                PropertyInfo prop = ring0.GetProperty("IsOpen", BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static);
                if (prop == null) return false;
                object val = prop.GetValue(null, null);
                return val is bool && (bool)val;
            }
            catch
            {
                return false;
            }
        }

        private static string GetRing0Status()
        {
            try
            {
                Type ring0 = typeof(Computer).Assembly.GetType("LibreHardwareMonitor.Hardware.Ring0");
                if (ring0 == null) return null;
                MethodInfo m = ring0.GetMethod("GetReport", BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static);
                if (m == null) return null;
                object res = m.Invoke(null, null);
                string text = res as string;
                if (string.IsNullOrWhiteSpace(text)) return null;
                var parts = new List<string>();
                foreach (string rawLine in text.Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries))
                {
                    string line = rawLine.Trim();
                    if (line.StartsWith("Status:", StringComparison.OrdinalIgnoreCase) ||
                        line.StartsWith("First Exception:", StringComparison.OrdinalIgnoreCase) ||
                        line.StartsWith("Second Exception:", StringComparison.OrdinalIgnoreCase))
                    {
                        parts.Add(line);
                    }
                }
                if (parts.Count > 0) return string.Join(" | ", parts.ToArray());
                return text.Trim();
            }
            catch
            {
                return null;
            }
        }

        private static double? CleanFloat(float? value)
        {
            if (!value.HasValue) return null;
            float v = value.Value;
            if (float.IsNaN(v) || float.IsInfinity(v)) return null;
            return Math.Round((double)v, 3);
        }

        private static bool IsElevated()
        {
            try
            {
                using (WindowsIdentity id = WindowsIdentity.GetCurrent())
                {
                    var principal = new WindowsPrincipal(id);
                    return principal.IsInRole(WindowsBuiltInRole.Administrator);
                }
            }
            catch
            {
                return false;
            }
        }
    }
}
