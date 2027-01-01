"""Appterisk's Linux WhatsApp call window. Launched only by the native shell."""
import os
import re
import sys

from PySide6.QtCore import QCoreApplication, QSocketNotifier, Qt, QTimer, QUrl
from PySide6.QtGui import QIcon
from PySide6.QtWidgets import QApplication, QLabel, QMainWindow, QMessageBox
from PySide6.QtWebEngineCore import (
    QWebEnginePage, QWebEnginePermission, QWebEngineProfile, QWebEngineSettings,
)
from PySide6.QtWebEngineWidgets import QWebEngineView

HOME = "https://web.whatsapp.com/"
CAPTURE = QWebEnginePermission.PermissionType
DEVICES = {
    CAPTURE.MediaAudioCapture: ("microphone",),
    CAPTURE.MediaVideoCapture: ("camera",),
    CAPTURE.MediaAudioVideoCapture: ("microphone", "camera"),
}


def official(url):
    return (url.isValid() and url.scheme() == "https" and
            url.host() == "web.whatsapp.com" and url.port(443) == 443 and
            not url.userInfo())


class CallPage(QWebEnginePage):
    def acceptNavigationRequest(self, url, kind, main):
        if not main:
            return True
        return official(url) or (url.toString() == "about:blank" and self.is_popup)

    def javaScriptConsoleMessage(self, *args):
        # Do not forward provider console messages to Appterisk logs.
        pass


class Calls(QMainWindow):
    def __init__(self, profile, account, denied, parent=None):
        super().__init__(parent, Qt.WindowType.Window)
        self.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
        self.setWindowTitle(f"Appterisk Calls — {account}")
        self.resize(1000 if not parent else 700, 760)
        self.account = account
        self.denied = denied
        self.popup = None
        self.view = QWebEngineView(self)
        self.setCentralWidget(self.view)
        self.page = CallPage(profile, self.view)
        self.page.is_popup = parent is not None
        self.view.setPage(self.page)
        self.page.permissionRequested.connect(self.permission)
        self.page.windowCloseRequested.connect(self.close)
        self.page.newWindowRequested.connect(self.open_popup)
        if parent is None:
            self.statusBar().addWidget(QLabel(
                "Link this window once with WhatsApp → Linked devices. Keep it open to receive and answer calls here."
            ))
            self.page.load(QUrl(HOME))

    def open_popup(self, request):
        if self.page.is_popup or not official(self.page.url()):
            return
        url = request.requestedUrl()
        if not (official(url) or url.isEmpty() or url.toString() == "about:blank"):
            return
        if self.popup:
            self.popup.raise_()
            self.popup.activateWindow()
            return
        self.popup = Calls(self.page.profile(), self.account, self.denied, self)
        self.popup.destroyed.connect(self.clear_popup)
        request.openIn(self.popup.page)
        self.popup.show()

    def clear_popup(self):
        self.popup = None

    def permission(self, request):
        devices = DEVICES.get(request.permissionType())
        if (not devices or not official(request.origin()) or
                self.denied.intersection(devices) or not self.isVisible()):
            request.deny()
            return
        prompt = QMessageBox(self)
        prompt.setWindowTitle("Appterisk Calls")
        prompt.setTextFormat(Qt.TextFormat.PlainText)
        prompt.setText(f"Allow web.whatsapp.com to use your {' and '.join(devices)} for {self.account}?")
        allow = prompt.addButton("Allow", QMessageBox.ButtonRole.AcceptRole)
        deny = prompt.addButton("Deny", QMessageBox.ButtonRole.RejectRole)
        prompt.setDefaultButton(deny)
        def decide(_):
            if request.isValid():
                if prompt.clickedButton() == allow and self.isVisible() and official(request.origin()):
                    request.grant()
                else:
                    request.deny()
            prompt.deleteLater()
        prompt.finished.connect(decide)
        QTimer.singleShot(60000, prompt, prompt.reject)
        prompt.open()


def main():
    directory, account, *denied = sys.argv[1:]
    os.umask(0o077)
    app = QApplication(["appterisk-messenger"])
    app.setApplicationName("Appterisk Calls")
    app.setDesktopFileName("appterisk-messenger")
    app.setWindowIcon(QIcon.fromTheme("appterisk-messenger"))
    profile = QWebEngineProfile("WhatsAppCalls", app)
    profile.setPersistentStoragePath(os.path.join(directory, "storage"))
    profile.setCachePath(os.path.join(directory, "cache"))
    profile.setPersistentPermissionsPolicy(QWebEngineProfile.PersistentPermissionsPolicy.AskEveryTime)
    # Keep the actual Chromium version. WhatsApp rejects the Qt wrapper token.
    profile.setHttpUserAgent(re.sub(r"QtWebEngine/[^ ]+ ", "", profile.httpUserAgent()))
    profile.downloadRequested.connect(lambda download: download.cancel())
    attr = QWebEngineSettings.WebAttribute
    profile.settings().setAttribute(attr.PlaybackRequiresUserGesture, False)
    profile.settings().setAttribute(attr.ScreenCaptureEnabled, False)
    profile.settings().setAttribute(attr.NavigateOnDropEnabled, False)
    window = Calls(profile, account, set(denied))
    window.show()

    # The shell owns the pipe. EOF also closes the window if the shell crashes.
    control = QSocketNotifier(0, QSocketNotifier.Type.Read, app)
    def command(*_):
        data = os.read(0, 256)
        if not data or b'q' in data:
            control.setEnabled(False)
            window.close()
            QCoreApplication.quit()
        else:
            window.showNormal()
            window.raise_()
            window.activateWindow()
    control.activated.connect(command)
    print("ready", flush=True)
    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
