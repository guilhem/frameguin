import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import Production from './production.js';

function assert(ok, message) {
    if (!ok)
        throw new Error(message);
}

async function waitFor(ready, message) {
    for (let attempt = 0; attempt < 100; attempt++) {
        if (ready())
            return;
        await new Promise(resolve => GLib.timeout_add_once(GLib.PRIORITY_DEFAULT, 20, resolve));
    }
    throw new Error(message);
}

export default class TestExtension extends Production {
    enable() {
        super.enable();
        this.run().then(() => console.log('FRAMEGUIN_TEST_PASS'))
            .catch(error => console.error(error));
    }

    async run() {
        const name = 'io.github.valeronm.Frameguin';
        const path = '/io/github/valeronm/Frameguin';
        const bus = Gio.DBus.session;
        const nameCall = (method, args) =>
            bus.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus',
                method, args, null, Gio.DBusCallFlags.NONE, -1, null);
        nameCall('RequestName', new GLib.Variant('(su)', [name, 0]));
        const api = '<node><interface name="io.github.valeronm.Frameguin1.Touchscreen">' +
            '<method name="GetEnabled"><arg type="b" direction="out"/></method>' +
            '<method name="SetEnabled"><arg type="b" direction="in"/></method></interface></node>';
        let enabled = true;
        let reads = 0;
        let writes = 0;
        let deny = false;
        let deferRead = false;
        let completeRead;
        const device = Gio.DBusExportedObject.wrapJSObject(api, {
            GetEnabledAsync(_args, invocation) {
                reads++;
                const state = enabled;
                const reply = () => invocation.return_value(new GLib.Variant('(b)', [state]));
                if (deferRead)
                    completeRead = reply;
                else
                    reply();
            },
            SetEnabledAsync([state], invocation) {
                writes++;
                if (deny) {
                    invocation.return_dbus_error('org.freedesktop.DBus.Error.AccessDenied', 'Test refusal');
                } else {
                    enabled = state;
                    invocation.return_value(null);
                }
            },
        });
        device.export(bus, path);

        const menu = Main.panel.statusArea.quickSettings.menu;
        const getTile = () => menu._grid.get_children().find(item => item.title === 'Touchscreen');
        const tile = getTile();
        const reopen = () => {
            menu.close();
            menu.open();
        };
        const click = () => {
            tile.checked = !tile.checked;
            tile.emit('clicked', 1);
        };

        assert(tile && !tile.visible && reads === 0, 'Tile or read before opening');
        menu.open();
        await waitFor(() => tile.visible && tile.reactive && tile.checked, 'Initial state');

        click();
        assert(tile.checked && !tile.reactive, 'State changed before confirmation');
        await waitFor(() => tile.reactive && !tile.checked, 'Successful write and readback');
        assert(!enabled && writes === 1 && reads === 2, 'Unexpected D-Bus calls');

        deny = true;
        click();
        await waitFor(() => tile.reactive && reads === 3, 'Readback after refusal');
        assert(!tile.checked && !enabled && writes === 2, 'Refusal changed the state');

        enabled = true;
        reopen();
        await waitFor(() => tile.checked && reads === 4, 'External change on reopening');

        device.unexport();
        reopen();
        await waitFor(() => !tile.visible, 'Tile stayed visible without an interface');

        device.export(bus, path);
        enabled = false;
        reopen();
        await waitFor(() => tile.visible && !tile.checked, 'Tile did not recover when the interface returned');

        nameCall('ReleaseName', new GLib.Variant('(s)', [name]));
        reopen();
        await waitFor(() => !tile.visible, 'Tile stayed visible without a daemon');
        nameCall('RequestName', new GLib.Variant('(su)', [name, 0]));
        reopen();
        await waitFor(() => tile.visible && !tile.checked, 'Tile did not recover after daemon restart');

        deferRead = true;
        reopen();
        await waitFor(() => completeRead, 'No pending read to cancel');
        super.disable();
        menu.close();
        super.enable();
        deferRead = false;
        enabled = true;
        menu.open();
        completeRead();
        await waitFor(() => getTile()?.visible && getTile()?.checked, 'State after reenabling');
        device.unexport();
    }
}
