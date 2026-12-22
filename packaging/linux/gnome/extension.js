// GNOME on Wayland tells programs nothing about other apps' windows. This answers Pulse over
// D-Bus: which windows are open (process, app id, number) and which is in front, and closes
// one the way its close button does. Read by src/desktop.rs.
import Gio from 'gi://Gio';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const API = `
<node>
  <interface name="org.pulse_acer.Windows">
    <method name="List"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
    <method name="Close"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
  </interface>
</node>`;

export default class PulseExtension extends Extension {
    enable() {
        this._api = Gio.DBusExportedObject.wrapJSObject(API, this);
        this._api.export(Gio.DBus.session, '/org/pulse_acer/Windows');
    }

    disable() {
        this._api?.unexport();
        this._api = null;
    }

    _windows() {
        return global.get_window_actors()
            .map(a => a.meta_window)
            .filter(w => w && !w.is_skip_taskbar() && w.get_pid() > 0);
    }

    List(_) {
        const front = global.display.focus_window;
        return JSON.stringify(this._windows().map(w => ({
            pid: w.get_pid(),
            cls: w.get_wm_class() ?? '',
            id: String(w.get_id()),
            x11: this._x11(w),
            on: w === front,
        })));
    }

    // an XWayland window's X11 number, from its description ("0x1c00004"); 0 for Wayland ones
    _x11(w) {
        const m = /^0x([0-9a-f]+)/.exec(w.get_description() ?? '');
        return m ? parseInt(m[1], 16) : 0;
    }

    Close(id) {
        this._windows().find(w => String(w.get_id()) === id)?.delete(global.get_current_time());
        return '';
    }
}
