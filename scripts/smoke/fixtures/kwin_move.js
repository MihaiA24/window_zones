function moveWindow() {
    const [windowId, ...frame] = ARGV;
    const move = enqueue('MoveWindow', new GLib.Variant('(siiuu)', [windowId, ...frame.map(Number)]));
    while (GLib.get_monotonic_time() < move.deadline) {
        const [complete, errorName, message] = requestResult(move);
        if (complete)
            return errorName || message ? `${errorName}: ${message}` : 'ok';
        GLib.usleep(25000);
    }
    return 'Timed out waiting for KWin MoveWindow result';
}

print(moveWindow());
