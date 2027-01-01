# Privacy

Public privacy policy: https://appterisk-solution.github.io/appterisk-messenger/privacy/

Publisher: Appterisk Solution (M) SDN BHD. Privacy/support contact: https://github.com/Appterisk-Solution/appterisk-messenger/issues (public; do not post private messages or authentication data).


Appterisk Messenger displays official messaging websites through Microsoft WebView2 on Windows, WKWebView on macOS and WebKitGTK or Qt WebEngine on Linux. Selecting or restoring an account connects to that provider, which processes information according to its own policies: [WhatsApp](https://www.whatsapp.com/legal/privacy-policy), [Telegram](https://telegram.org/privacy), and [Discord](https://discord.com/privacy).

Account names, IDs, ordering, preferences and permission decisions are stored locally in SQLite. Browser cookies, website storage and linked-device sessions remain in separate local browser profiles. The application metadata database does not store message content, passwords or provider authentication tokens. Removing an account retains its browser profile.

On Linux, Appterisk Calls opens WhatsApp Web in a separate linked-device session per account. The call browser stores its data under `call-profiles/<account ID>` in Appterisk’s local data directory. WhatsApp can access the microphone and camera with your permission. Screen sharing is disabled. Locking Appterisk closes the call windows. Removing an account retains local browser profiles. To end access, sign out of the chat and call sessions or unlink both from your phone.

On Linux, dropping a local PDF on an open chat shares its filename and contents with the visible messaging service. The service can process it before you press Send. Appterisk reads the PDF on drop and creates no temporary copy.

On Linux, when you paste a clipboard image into a chat editor, Appterisk passes the image in memory to the focused service website. The website can process the image as soon as you paste it. Appterisk does not save a temporary image or give the site direct clipboard access.

On Linux, optional WhatsApp alerts use website notifications and unread counts. Message previews are hidden by default. Turning off Hide message previews sends the sender and message provided by WhatsApp to the desktop notification service. Your desktop may retain them in notification history or display them on the lock screen depending on system settings. Appterisk does not log the text. Unread-count alerts never contain message text. Download history, including names and saved paths, is kept in memory for the session. Saved attachments remain on disk. Linux updates are installed manually.

For the standalone Windows edition, automatic update checks are enabled by default and connect to GitHub at startup and periodically. Users can disable automatic checks in Settings → Updates. Manual checks and downloads also contact GitHub; GitHub and network infrastructure receive ordinary connection metadata such as the source IP address. See [GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

Microsoft WebView2 and Windows may make their own runtime, update and diagnostic connections under Microsoft's policies and system settings. See [WebView2 privacy considerations](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy).

Appterisk has no separate application backend. Local diagnostic logs may contain application versions, profile identifiers, local paths and non-sensitive browser lifecycle metadata. Diagnostics must not collect authentication secrets or private message content. Review logs before sharing them publicly. Provider website behavior and third-party runtime processing are outside Appterisk's control.

The Microsoft Store build instead uses Microsoft Store for application updates and does not initialize the standalone GitHub updater. Microsoft Store processing follows Microsoft's policies. The Store edition uses separate Windows-managed package storage; resetting or uninstalling it may remove its local accounts and browser sessions. Standalone profiles are not imported or modified by the Store edition; switching editions may require linking accounts again.
