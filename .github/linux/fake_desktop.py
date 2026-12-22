"""Stands in for a music player (MPRIS) and a notification service on the session bus, and
sends a notification every two seconds, so `pulse --check` has something to see. For GitHub Actions only."""
import sys
from gi.repository import Gio, GLib

COVER = sys.argv[1]
PLAYER = """<node><interface name="org.mpris.MediaPlayer2.Player">
<method name="PlayPause"/>
<property name="PlaybackStatus" type="s" access="read"/><property name="Metadata" type="a{sv}" access="read"/>
</interface></node>"""
NOTES = """<node><interface name="org.freedesktop.Notifications">
<method name="Notify"><arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/><arg type="a{sv}" direction="in"/><arg type="i" direction="in"/><arg type="u" direction="out"/></method>
</interface></node>"""


def prop(_c, _s, _p, _i, name):
    if name == "PlaybackStatus":
        return GLib.Variant("s", "Playing")
    return GLib.Variant("a{sv}", {
        "xesam:title": GLib.Variant("s", "Test song"),
        "xesam:artist": GLib.Variant("as", ["Nobody"]),
        "mpris:artUrl": GLib.Variant("s", "file://" + COVER),
    })


def call(_c, _s, _p, _i, method, _a, inv):
    inv.return_value(GLib.Variant("(u)", (1,)) if method == "Notify" else None)


bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.register_object("/org/mpris/MediaPlayer2", Gio.DBusNodeInfo.new_for_xml(PLAYER).interfaces[0], call, prop, None)
bus.register_object("/org/freedesktop/Notifications", Gio.DBusNodeInfo.new_for_xml(NOTES).interfaces[0], call, None, None)
Gio.bus_own_name_on_connection(bus, "org.mpris.MediaPlayer2.test", 0, None, None)
Gio.bus_own_name_on_connection(bus, "org.freedesktop.Notifications", 0, None, None)


def notify():
    other = Gio.DBusConnection.new_for_address_sync(
        Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION),
        Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION)
    args = GLib.Variant("(susssasa{sv}i)", ("test", 0, "", "Hello", "There", [], {}, 1000))
    other.call("org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", args, None, 0, 1000, None, None)
    return True


GLib.timeout_add(2000, notify)
GLib.MainLoop().run()
