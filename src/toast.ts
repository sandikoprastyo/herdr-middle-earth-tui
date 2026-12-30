// A Windows notification. Silent: Herdr already plays its own sound for the same moment.
import { execFile } from "node:child_process";

// The texts go through the environment, so nothing an agent wrote is ever parsed as script.
const SCRIPT = `$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent('ToastText02')
$text = $xml.GetElementsByTagName('text')
$null = $text.Item(0).AppendChild($xml.CreateTextNode($env:HME_TITLE))
$null = $text.Item(1).AppendChild($xml.CreateTextNode($env:HME_BODY))
$audio = $xml.CreateElement('audio'); $audio.SetAttribute('silent', 'true')
$null = $xml.DocumentElement.AppendChild($audio)
$app = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe'
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app).Show([Windows.UI.Notifications.ToastNotification]::new($xml))`;

// Never rejects for a missing toast: the status line matters more.
export const toast = (title: string, body: string) => new Promise<void>((resolve) => {
  execFile("powershell", ["-NoProfile", "-NonInteractive", "-Command", SCRIPT],
    { windowsHide: true, timeout: 10_000, env: { ...process.env, HME_TITLE: title, HME_BODY: body } },
    (error, _stdout, stderr) => {
      if (error) console.error(stderr.trim() || error.message);
      resolve();
    });
});
