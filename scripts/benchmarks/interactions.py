"""Optional OS evidence on a disposable hosted desktop, after all measurements."""
import json
import os
from pathlib import Path
import subprocess
import sys


def interactions(binary, env, fixture):
    if os.getenv("GITHUB_ACTIONS") != "true" or os.getenv("OS_INTERACTIONS") != "1":
        return
    if sys.platform not in ("darwin", "win32"):
        return
    app = subprocess.Popen([binary], env=dict(env, PROFILE_MODE="os"),
                           stdout=subprocess.PIPE, text=True)
    report = {}

    def run(*cmd):
        try:
            return subprocess.check_output(cmd, text=True, stderr=subprocess.DEVNULL,
                                           timeout=12).strip()
        except (OSError, subprocess.SubprocessError):
            return ""

    def windows(script):
        return run("powershell.exe", "-NoProfile", "-NonInteractive", "-Command", script)

    try:
        output, _ = app.communicate(timeout=35)
        if app.returncode or "SHOT profile actionsDone" not in output:
            raise RuntimeError("Incomplete OS exercise")
        text = (windows("Get-Clipboard -Raw") if os.name == "nt" else run("pbpaste"))
        try:
            copied = bool(text) and Path(text).samefile(fixture/"Journal 42.txt")
        except (OSError, ValueError):
            copied = False
        report["clipboard"] = "PASSED" if copied else "BLOCKED"
        for marker in ("clipboardUnavailable","noActivation","clipboardAcknowledged","clipboardDenied"):
            if "SHOT profile "+marker in output:
                report[marker] = "observed"
        for key in ("open", "reveal"):
            report[key + "Request"] = "PASSED" if "SHOT profile "+key+"Accepted" in output else "FAILED"
        if "FAILED" in report.values():
            raise RuntimeError("OS rejected a generated text file action")
    except subprocess.TimeoutExpired:
        report["application"] = "BLOCKED"
        raise
    finally:
        if app.poll() is None:
            app.kill()
            app.wait()
        Path("reports/os.json").write_text(json.dumps(report))

    # Keep the modal picker independent of clipboard and file requests.
    report["picker"] = "NOT EXECUTED"
    if sys.platform == "win32":
        dialog = subprocess.Popen([binary], env=dict(env, PROFILE_MODE="picker"),
                                  stdout=subprocess.PIPE, text=True)
        try:
            result = windows(f"""
                $ErrorActionPreference = 'Stop'
                Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
                $desktop = [System.Windows.Automation.AutomationElement]::RootElement
                $pidFilter = [System.Windows.Automation.PropertyCondition]::new(
                    [System.Windows.Automation.AutomationElement]::ProcessIdProperty,
                    [int]{dialog.pid})
                for ($i = 0; $i -lt 40; $i++) {{
                  foreach ($w in $desktop.FindAll([System.Windows.Automation.TreeScope]::Children,$pidFilter)) {{
                    if ($w.Current.Name -eq 'Choose an indexed folder' -or $w.Current.ClassName -eq '#32770') {{
                      $w.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close()
                      'cancelled'
                      exit
                    }}
                  }}
                  Start-Sleep -Milliseconds 200
                }}
            """)
            report["picker"] = "BLOCKED"
            if result == "cancelled":
                output, _ = dialog.communicate(timeout=20)
                if not dialog.returncode and "SHOT profile pickerClosed" in output:
                    report["picker"] = "PASSED"
        except subprocess.TimeoutExpired:
            report["picker"] = "BLOCKED"
        finally:
            if dialog.poll() is None:
                dialog.kill()
                dialog.wait()
    Path("reports/os.json").write_text(json.dumps(report))
