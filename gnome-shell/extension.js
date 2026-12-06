import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {QuickToggle, SystemIndicator} from 'resource:///org/gnome/shell/ui/quickSettings.js';

const BUS_NAME = 'io.github.valeronm.Frameguin';
const OBJECT_PATH = '/io/github/valeronm/Frameguin';
const INTERFACE = 'io.github.valeronm.Frameguin1.Touchscreen';

function call(method, parameters, replyType, cancellable) {
    const bus = Gio.DBus.system;
    const flags = method === 'SetEnabled'
        ? Gio.DBusCallFlags.ALLOW_INTERACTIVE_AUTHORIZATION
        : Gio.DBusCallFlags.NONE;
    const timeout = method === 'SetEnabled' ? GLib.MAXINT32 : -1;
    return new Promise((resolve, reject) => {
        bus.call(BUS_NAME, OBJECT_PATH, INTERFACE, method, parameters,
            new GLib.VariantType(replyType), flags, timeout, cancellable, (connection, result) => {
                try {
                    resolve(connection.call_finish(result).deepUnpack());
                } catch (error) {
                    reject(error);
                }
            });
    });
}

function isUnavailable(error) {
    return [
        Gio.DBusError.SERVICE_UNKNOWN,
        Gio.DBusError.UNKNOWN_OBJECT,
        Gio.DBusError.UNKNOWN_INTERFACE,
        Gio.DBusError.UNKNOWN_METHOD,
    ].some(code => error.matches(Gio.dbus_error_quark(), code));
}

export default class TouchscreenExtension extends Extension {
    #indicator;
    #toggle;
    #menu;
    #menuSignal;
    #pending = null;

    enable() {
        this.#toggle = new QuickToggle({
            title: this.gettext('Touchscreen'),
            iconName: 'video-display-symbolic',
            toggleMode: true,
            visible: false,
            reactive: false,
        });
        this.#toggle.connect('clicked', toggle => {
            const requested = toggle.checked;
            // St toggles before emitting clicked. Keep the last confirmed state while polkit runs.
            toggle.checked = !requested;
            void this.#sync(requested);
        });
        this.#indicator = new SystemIndicator();
        this.#indicator.quickSettingsItems.push(this.#toggle);
        const quickSettings = Main.panel.statusArea.quickSettings;
        quickSettings.addExternalIndicator(this.#indicator);
        this.#menu = quickSettings.menu;
        this.#menuSignal = this.#menu.connect('open-state-changed', (_menu, open) => {
            if (open)
                void this.#sync();
        });
        if (this.#menu.isOpen)
            void this.#sync();
    }

    disable() {
        this.#menu.disconnect(this.#menuSignal);
        this.#pending?.cancel();
        this.#pending = null;
        this.#toggle.destroy();
        this.#indicator.destroy();
        this.#toggle = this.#indicator = this.#menu = null;
    }

    async #sync(requested) {
        if (this.#pending)
            return;

        const cancellable = new Gio.Cancellable();
        this.#pending = cancellable;
        const toggle = this.#toggle;
        toggle.reactive = false;
        toggle.canFocus = false;
        try {
            if (requested !== undefined) {
                try {
                    await call('SetEnabled', new GLib.Variant('(b)', [requested]), '()', cancellable);
                } catch (error) {
                    if (cancellable.is_cancelled())
                        return;
                    Gio.DBusError.strip_remote_error(error);
                    Main.notify(this.gettext('Could not change the touchscreen'), error.message);
                }
            }

            const [enabled] = await call('GetEnabled', null, '(b)', cancellable);
            if (cancellable.is_cancelled())
                return;
            toggle.checked = enabled;
            toggle.subtitle = enabled ? this.gettext('On') : this.gettext('Off');
            toggle.visible = toggle.reactive = toggle.canFocus = true;
        } catch (error) {
            if (cancellable.is_cancelled())
                return;
            if (isUnavailable(error))
                toggle.visible = false;
            else
                toggle.subtitle = this.gettext('Unavailable');
        } finally {
            if (this.#pending === cancellable)
                this.#pending = null;
        }
    }
}
