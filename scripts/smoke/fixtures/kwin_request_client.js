import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

const address = GLib.getenv('DBUS_SESSION_BUS_ADDRESS');
const valid = GLib.getenv('KDE_VALID_HOTKEY');
const connection = Gio.DBusConnection.new_for_address_sync(
    address,
    Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT |
    Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,
    null,
    null);
const proxy = Gio.DBusProxy.new_sync(
    connection,
    Gio.DBusProxyFlags.NONE,
    null,
    'org.window_zones.KWin',
    '/org/window_zones/KWin',
    'org.window_zones.KWin4',
    null);

function enqueue(method, payload) {
    const reply = proxy.call_sync(method, payload, Gio.DBusCallFlags.NONE, 5000, null);
    const [id, timeoutMs] = reply.deep_unpack();
    return {id, deadline: GLib.get_monotonic_time() + timeoutMs * 1000};
}

function request(keys) {
    return enqueue('RegisterHotkeys', new GLib.Variant('(s)', [JSON.stringify(keys)]));
}

function requestResult(request) {
    const reply = proxy.call_sync(
        'GetRequestResult',
        new GLib.Variant('(s)', [String(request.id)]),
        Gio.DBusCallFlags.NONE,
        5000,
        null);
    return reply.deep_unpack();
}

function poll(seconds) {
    const deadline = Date.now() + seconds * 1000;
    while (Date.now() < deadline) {
        try {
            const result = proxy.call_sync(
                'GetNextHotkey',
                new GLib.Variant('()', []),
                Gio.DBusCallFlags.NONE,
                5000,
                null).deep_unpack();
            if (result[0])
                print(`EVENT ${result[1]}`);
        } catch (_) {
        }
        GLib.usleep(100000);
    }
}

