# A silent Windows notification of HME_TITLE and HME_BODY, shared by the TS and Rust status lines.
# Silent: Herdr already plays its own sound. The texts come through the environment, so nothing
# an agent wrote is ever parsed as script.
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent('ToastText02')
$text = $xml.GetElementsByTagName('text')
$null = $text.Item(0).AppendChild($xml.CreateTextNode($env:HME_TITLE))
$null = $text.Item(1).AppendChild($xml.CreateTextNode($env:HME_BODY))
$audio = $xml.CreateElement('audio'); $audio.SetAttribute('silent', 'true')
$null = $xml.DocumentElement.AppendChild($audio)
$app = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app).Show([Windows.UI.Notifications.ToastNotification]::new($xml))
