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
        # Only this test instance and its generated .txt file may be targeted.
        if sys.platform == "win32":
            result = windows(f"""
                Add-Type -AssemblyName UIAutomationClient
                $ui = [System.Windows.Automation.AutomationElement]
                $scope = [System.Windows.Automation.TreeScope]
                $all = [System.Windows.Automation.Condition]::TrueCondition
                for ($i = 0; $i -lt 40; $i++) {{
                  foreach ($w in $ui::RootElement.FindAll($scope::Children,$all)) {{
                    if ($w.Current.ProcessId -eq {app.pid} -and $w.Current.Name -eq 'Choose an indexed folder') {{
                      $cancel = New-Object System.Windows.Automation.PropertyCondition($ui::AutomationIdProperty,'2')
                      $button = $w.FindFirst($scope::Descendants,$cancel)
                      if ($button) {{
                        $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
                        'cancelled'
                        exit
                      }}
                    }}
                  }}
                  Start-Sleep -Milliseconds 200
                }}
            """)
            report["picker"] = "PASSED" if result == "cancelled" else "BLOCKED"
        else:
            report["picker"] = "NOT EXECUTED"
        output, _ = app.communicate(timeout=35)
        if app.returncode or "SHOT profile actionsDone" not in output:
            raise RuntimeError("Incomplete OS exercise")
        text = (windows("Get-Clipboard -Raw") if os.name == "nt" else run("pbpaste"))
        try:
            copied = bool(text) and Path(text).samefile(fixture/"Journal 42.txt")
        except (OSError, ValueError):
            copied = False
        report["clipboard"] = "PASSED" if copied else "BLOCKED"
        for key in ("open", "reveal"):
            report[key + "Request"] = "PASSED" if "SHOT profile "+key+"Accepted" in output else "FAILED"
        if "FAILED" in report.values():
            raise RuntimeError("OS rejected a generated text file action")
    except subprocess.TimeoutExpired:
        report["application"] = "BLOCKED"
        if report.get("picker") != "BLOCKED":
            raise
    finally:
        if app.poll() is None:
            app.kill()
            app.wait()
        Path("reports/os.json").write_text(json.dumps(report))
