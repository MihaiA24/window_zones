use crate::{
    DisplayGeometry, FocusedWindow, Rect, WindowId, WindowMove, WindowSystem, WindowSystemError,
};

mod hotkeys;
pub use hotkeys::X11HotkeySystem;

use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::ErrorKind;
use x11rb::protocol::randr::ConnectionExt as RandrConnectionExt;
use x11rb::protocol::xproto::{self, AtomEnum, ConnectionExt as XProtoConnectionExt, Window};
use x11rb::rust_connection::RustConnection;

const ACTIVE_WINDOW_ATOM: &str = "_NET_ACTIVE_WINDOW";

#[derive(Debug, Default)]
pub struct X11WindowSystem;

impl X11WindowSystem {
    pub fn new() -> Self {
        Self
    }

    fn connect() -> Result<(RustConnection, usize), WindowSystemError> {
        x11rb::connect(None)
            .map_err(|error| WindowSystemError::Platform(format!("x11 connect failed: {error}")))
    }

    fn root_window(
        conn: &RustConnection,
        screen_index: usize,
    ) -> Result<Window, WindowSystemError> {
        let root = conn
            .setup()
            .roots
            .get(screen_index)
            .ok_or_else(|| {
                WindowSystemError::Platform("invalid X11 screen index in setup".to_string())
            })?
            .root;
        Ok(root)
    }

    fn active_window_id(
        conn: &RustConnection,
        root: Window,
    ) -> Result<Option<Window>, WindowSystemError> {
        let atom = intern_atom(conn, ACTIVE_WINDOW_ATOM)?;

        let reply = conn
            .get_property(false, root, atom, AtomEnum::WINDOW, 0, 1)
            .map_err(|error| {
                WindowSystemError::Platform(format!("failed to query _NET_ACTIVE_WINDOW: {error}"))
            })?
            .reply()
            .map_err(|error| {
                WindowSystemError::Platform(format!(
                    "failed to fetch _NET_ACTIVE_WINDOW reply: {error}"
                ))
            })?;

        let Some(raw) = reply.value32().and_then(|mut values| values.next()) else {
            return Ok(None);
        };

        if raw != 0 {
            return Ok(Some(raw));
        }

        let focused = conn
            .get_input_focus()
            .map_err(|error| {
                WindowSystemError::Platform(format!("failed to query focused window: {error}"))
            })?
            .reply()
            .map_err(|error| {
                WindowSystemError::Platform(format!("failed to read focused window reply: {error}"))
            })?;

        if focused.focus == 0 {
            Ok(None)
        } else {
            Ok(Some(focused.focus))
        }
    }

    fn frame_extents(
        conn: &RustConnection,
        window: Window,
    ) -> Result<FrameExtents, WindowSystemError> {
        Ok(FrameExtents {
            wm: Self::read_frame_extents(conn, window, "_NET_FRAME_EXTENTS")?,
            gtk: Self::read_frame_extents(conn, window, "_GTK_FRAME_EXTENTS")?,
        })
    }

    fn read_frame_extents(
        conn: &RustConnection,
        window: Window,
        name: &str,
    ) -> Result<[u32; 4], WindowSystemError> {
        let atom = intern_atom(conn, name)?;
        let reply = conn
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 4)
            .map_err(|error| {
                WindowSystemError::Platform(format!("failed to query {name}: {error}"))
            })?
            .reply()
            .map_err(|error| window_reply_error(window, &format!("read {name}"), error))?;

        if reply.type_ == u32::from(AtomEnum::NONE) {
            return Ok([0; 4]);
        }
        reply
            .value32()
            .filter(|_| {
                reply.type_ == u32::from(AtomEnum::CARDINAL)
                    && reply.value_len == 4
                    && reply.bytes_after == 0
            })
            .and_then(|mut values| {
                Some([
                    values.next()?,
                    values.next()?,
                    values.next()?,
                    values.next()?,
                ])
            })
            .ok_or_else(|| WindowSystemError::Platform(format!("invalid {name} property")))
    }

    fn focused_window_geometry(
        conn: &RustConnection,
        window: Window,
        root: Window,
    ) -> Result<Rect, WindowSystemError> {
        let client = Self::client_geometry(conn, window, root)?;
        Self::frame_extents(conn, window)?.visible_frame(client)
    }

    fn client_geometry(
        conn: &RustConnection,
        window: Window,
        root: Window,
    ) -> Result<Rect, WindowSystemError> {
        let geometry = conn
            .get_geometry(window)
            .map_err(|error| {
                WindowSystemError::Platform(format!("failed to query window geometry: {error}"))
            })?
            .reply()
            .map_err(|error| window_reply_error(window, "read window geometry", error))?;

        let origin = conn
            .translate_coordinates(window, root, 0, 0)
            .map_err(|error| {
                WindowSystemError::Platform(format!("failed to translate window origin: {error}"))
            })?
            .reply()
            .map_err(|error| window_reply_error(window, "read window origin", error))?;
        Ok(Rect::new(
            i32::from(origin.dst_x),
            i32::from(origin.dst_y),
            u32::from(geometry.width),
            u32::from(geometry.height),
        ))
    }
}

impl WindowSystem for X11WindowSystem {
    fn focused_window(&self) -> Result<Option<FocusedWindow>, WindowSystemError> {
        let (conn, screen_index) = Self::connect()?;
        let root = Self::root_window(&conn, screen_index)?;

        let window = match Self::active_window_id(&conn, root)? {
            Some(window) => window,
            None => return Ok(None),
        };

        let geometry = Self::focused_window_geometry(&conn, window, root)?;
        Ok(Some(FocusedWindow::new(
            WindowId::new(window.to_string()),
            geometry,
        )))
    }

    fn displays(&self) -> Result<Vec<DisplayGeometry>, WindowSystemError> {
        let (conn, screen_index) = Self::connect()?;
        let root = Self::root_window(&conn, screen_index)?;
        collect_displays(&conn, root)
    }

    fn move_window(&mut self, window_move: &WindowMove) -> Result<(), WindowSystemError> {
        let (conn, screen_index) = Self::connect()?;
        let root = Self::root_window(&conn, screen_index)?;

        let window = window_move.window.as_str().parse::<Window>().map_err(|_| {
            WindowSystemError::Platform(
                "invalid X11 window id; select an existing window".to_string(),
            )
        })?;
        let clients = property_values(&conn, root, "_NET_CLIENT_LIST", AtomEnum::WINDOW, u32::MAX)?;
        if window == 0 || !clients.contains(&window) {
            return Err(WindowSystemError::WindowGone(window_move.window.clone()));
        }
        conn.get_window_attributes(window)
            .map_err(|error| {
                WindowSystemError::Platform(format!("failed to query window: {error}"))
            })?
            .reply()
            .map_err(|error| window_reply_error(window, "query window", error))?;

        let mut atoms = [0; 5];
        for (atom, name) in atoms.iter_mut().zip([
            "_NET_WM_STATE",
            "_NET_WM_STATE_MAXIMIZED_HORZ",
            "_NET_WM_STATE_MAXIMIZED_VERT",
            "_NET_WM_STATE_SHADED",
            "_NET_WM_STATE_FULLSCREEN",
        ]) {
            *atom = intern_atom(&conn, name)?;
        }
        let [state, maximized_horz, maximized_vert, shaded, fullscreen] = atoms;
        let states = property_values(&conn, window, "_NET_WM_STATE", AtomEnum::ATOM, u32::MAX)?;
        if states.contains(&fullscreen) {
            return Err(WindowSystemError::Platform(
                "cannot move a fullscreen X11 window; leave fullscreen first".to_string(),
            ));
        }
        let hints = property_values(&conn, window, "WM_NORMAL_HINTS", AtomEnum::WM_SIZE_HINTS, 9)?;
        if is_fixed_size(&hints) {
            return Err(WindowSystemError::Platform(
                "cannot move a non-resizable X11 window".to_string(),
            ));
        }
        let extents = Self::frame_extents(&conn, window)?;
        let mut request = extents.configure_rect(window_move.target)?;
        let restore_states = [maximized_horz, maximized_vert, shaded];
        let restoring = states.iter().any(|atom| restore_states.contains(atom));
        let before = extents.visible_frame(Self::client_geometry(&conn, window, root)?)?;
        let result = (|| {
            if restoring {
                for removed in [[maximized_horz, maximized_vert], [shaded, 0]] {
                    let event = xproto::ClientMessageEvent::new(
                        32,
                        window,
                        state,
                        [0, removed[0], removed[1], 2, 0],
                    );
                    conn.send_event(
                        false,
                        root,
                        xproto::EventMask::SUBSTRUCTURE_REDIRECT
                            | xproto::EventMask::SUBSTRUCTURE_NOTIFY,
                        event,
                    )
                    .map_err(|error| {
                        WindowSystemError::Platform(format!("failed to restore window: {error}"))
                    })?
                    .check()
                    .map_err(|error| window_reply_error(window, "restore window", error))?;
                }
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
                loop {
                    let states =
                        property_values(&conn, window, "_NET_WM_STATE", AtomEnum::ATOM, u32::MAX)?;
                    if !states.iter().any(|atom| restore_states.contains(atom)) {
                        break;
                    }
                    if std::time::Instant::now() >= deadline {
                        return Err(WindowSystemError::Platform(
                        "X11 window manager did not restore the window; unmaximize or unshade it first".to_string(),
                    ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                request = Self::frame_extents(&conn, window)?.configure_rect(window_move.target)?;
            }

            let values = xproto::ConfigureWindowAux::new()
                .x(request.x)
                .y(request.y)
                .width(request.width)
                .height(request.height)
                .border_width(0);

            // The server acknowledgement only queues the WM's ConfigureRequest.
            conn.configure_window(window, &values)
                .map_err(|error| {
                    WindowSystemError::Platform(format!(
                        "failed to configure focused window: {error}"
                    ))
                })?
                .check()
                .map_err(|error| window_reply_error(window, "configure window", error))?;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
            observe_placement(
                before,
                window_move.target,
                || Self::focused_window_geometry(&conn, window, root),
                || {
                    if std::time::Instant::now() >= deadline {
                        return false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    true
                },
            )
        })();
        result.map_err(|error| {
            if matches!(
                error,
                WindowSystemError::WindowGone(_) | WindowSystemError::PartialMove { .. }
            ) {
                return error;
            }
            match Self::focused_window_geometry(&conn, window, root) {
                Ok(observed) if observed != before => WindowSystemError::PartialMove {
                    observed,
                    message: error.to_string(),
                },
                Err(gone @ WindowSystemError::WindowGone(_)) => gone,
                _ => error,
            }
        })
    }
}

fn observe_placement(
    before: Rect,
    target: Rect,
    mut observe: impl FnMut() -> Result<Rect, WindowSystemError>,
    mut wait: impl FnMut() -> bool,
) -> Result<(), WindowSystemError> {
    loop {
        let observed = observe()?;
        if observed == target {
            return Ok(());
        }
        if wait() {
            continue;
        }
        let message = format!(
            "X11 window manager did not apply placement: requested {target:?}, observed {observed:?}"
        );
        return Err(if observed != before {
            WindowSystemError::PartialMove { observed, message }
        } else {
            WindowSystemError::Platform(message)
        });
    }
}

struct FrameExtents {
    wm: [u32; 4],
    gtk: [u32; 4],
}

impl FrameExtents {
    fn visible_frame(&self, client: Rect) -> Result<Rect, WindowSystemError> {
        let [left, right, top, bottom] = self.visible_extents();
        offset_frame(client, -left, -top, left + right, top + bottom).ok_or_else(|| {
            WindowSystemError::Platform("window frame geometry is out of range".to_string())
        })
    }

    fn configure_rect(&self, target: Rect) -> Result<Rect, WindowSystemError> {
        let [left, right, top, bottom] = self.visible_extents();
        // ConfigureRequest positions the WM frame but sizes the X client.
        offset_frame(
            target,
            -i64::from(self.gtk[0]),
            -i64::from(self.gtk[2]),
            -left - right,
            -top - bottom,
        )
        .ok_or_else(|| {
            WindowSystemError::Platform("target size does not contain the window frame".to_string())
        })
    }

    fn visible_extents(&self) -> [i64; 4] {
        std::array::from_fn(|i| i64::from(self.wm[i]) - i64::from(self.gtk[i]))
    }
}

fn offset_frame(rect: Rect, dx: i64, dy: i64, dw: i64, dh: i64) -> Option<Rect> {
    let x = i32::try_from(i64::from(rect.x) + dx).ok()?;
    let y = i32::try_from(i64::from(rect.y) + dy).ok()?;
    let width = u32::try_from(i64::from(rect.width) + dw).ok()?;
    let height = u32::try_from(i64::from(rect.height) + dh).ok()?;
    (width > 0 && height > 0).then_some(Rect::new(x, y, width, height))
}

fn is_fixed_size(hints: &[u32]) -> bool {
    const MIN_AND_MAX_SIZE: u32 = (1 << 4) | (1 << 5);
    hints.len() >= 9
        && hints[0] & MIN_AND_MAX_SIZE == MIN_AND_MAX_SIZE
        && hints[5] > 0
        && hints[6] > 0
        && hints[5] == hints[7]
        && hints[6] == hints[8]
}

/// RandR monitor usable areas, with EWMH dock/panel reservations removed.
fn collect_displays(
    conn: &RustConnection,
    root: Window,
) -> Result<Vec<DisplayGeometry>, WindowSystemError> {
    let monitors_reply = conn
        .randr_get_monitors(root, true)
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to query X11 monitors: {error}"))
        })?
        .reply()
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to read X11 monitor reply: {error}"))
        })?;

    if monitors_reply.monitors.is_empty() {
        return Ok(Vec::new());
    }

    let geometry = conn
        .get_geometry(root)
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to query root geometry: {error}"))
        })?
        .reply()
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to read root geometry: {error}"))
        })?;
    let root_width = u32::from(geometry.width);
    let root_height = u32::from(geometry.height);
    let struts = collect_struts(conn, root, root_width, root_height)?;
    Ok(monitors_reply
        .monitors
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| {
            let id = if monitor.name == 0 {
                format!("x11-monitor-{index}")
            } else {
                format!("x11-monitor-{}", monitor.name)
            };
            let bounds = Rect::new(
                i32::from(monitor.x),
                i32::from(monitor.y),
                u32::from(monitor.width),
                u32::from(monitor.height),
            );
            DisplayGeometry::new(id, usable_area(bounds, root_width, root_height, &struts))
        })
        .collect())
}

fn intern_atom(conn: &RustConnection, name: &str) -> Result<u32, WindowSystemError> {
    conn.intern_atom(false, name.as_bytes())
        .map_err(|error| WindowSystemError::Platform(format!("failed to intern {name}: {error}")))?
        .reply()
        .map(|reply| reply.atom)
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to read {name} atom: {error}"))
        })
}

fn window_reply_error(window: Window, operation: &str, error: ReplyError) -> WindowSystemError {
    if matches!(&error, ReplyError::X11Error(error) if error.error_kind == ErrorKind::Window) {
        WindowSystemError::WindowGone(WindowId::new(window.to_string()))
    } else {
        WindowSystemError::Platform(format!("failed to {operation}: {error}"))
    }
}

fn property_values(
    conn: &RustConnection,
    window: Window,
    name: &str,
    type_: AtomEnum,
    length: u32,
) -> Result<Vec<u32>, WindowSystemError> {
    let atom = intern_atom(conn, name)?;
    let reply = conn
        .get_property(false, window, atom, type_, 0, length)
        .map_err(|error| WindowSystemError::Platform(format!("failed to query {name}: {error}")))?
        .reply()
        .map_err(|error| window_reply_error(window, &format!("read {name}"), error))?;
    Ok(reply
        .value32()
        .map(|values| values.collect())
        .unwrap_or_default())
}

#[derive(Debug, Clone, Copy)]
struct Strut {
    edges: [u32; 4],
    // Inclusive start/end coordinates: left Y, right Y, top X, bottom X.
    ranges: [u32; 8],
}

impl Strut {
    fn from_values(values: &[u32], root_width: u32, root_height: u32) -> Option<Self> {
        let edges = values.get(..4)?.try_into().ok()?;
        let ranges = match values.len() {
            12 => values[4..].try_into().ok()?,
            4 => [
                0,
                root_height.saturating_sub(1),
                0,
                root_height.saturating_sub(1),
                0,
                root_width.saturating_sub(1),
                0,
                root_width.saturating_sub(1),
            ],
            _ => return None,
        };
        Some(Self { edges, ranges })
    }
}

fn collect_struts(
    conn: &RustConnection,
    root: Window,
    root_width: u32,
    root_height: u32,
) -> Result<Vec<Strut>, WindowSystemError> {
    let clients = property_values(conn, root, "_NET_CLIENT_LIST", AtomEnum::WINDOW, u32::MAX)?;
    let current_desktop =
        property_values(conn, root, "_NET_CURRENT_DESKTOP", AtomEnum::CARDINAL, 1)?
            .first()
            .copied();
    let mut windows = conn
        .query_tree(root)
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to query root windows: {error}"))
        })?
        .reply()
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to read root windows: {error}"))
        })?
        .children;
    windows.extend(&clients);
    windows.sort_unstable();
    windows.dedup();
    let partial = intern_atom(conn, "_NET_WM_STRUT_PARTIAL")?;
    let legacy = intern_atom(conn, "_NET_WM_STRUT")?;
    // Queue every property-list request before waiting; only docks need eligibility queries.
    let properties = windows
        .iter()
        .map(|&window| conn.list_properties(window))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to list X11 window properties: {error}"))
        })?;
    let mut struts = Vec::new();
    for (window, properties) in windows.into_iter().zip(properties) {
        let result = match properties.reply() {
            Ok(reply) if reply.atoms.contains(&partial) || reply.atoms.contains(&legacy) => {
                window_strut(
                    conn,
                    window,
                    clients.contains(&window),
                    current_desktop,
                    root_width,
                    root_height,
                )
            }
            Ok(_) => continue,
            Err(error) => Err(window_reply_error(window, "list window properties", error)),
        };
        match result {
            Ok(Some(strut)) => struts.push(strut),
            Ok(None) | Err(WindowSystemError::WindowGone(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(struts)
}

fn strut_window_is_eligible(
    managed: bool,
    override_redirect: bool,
    map_state: xproto::MapState,
    wm_state: Option<u32>,
    desktop: Option<u32>,
    current_desktop: Option<u32>,
) -> bool {
    // Managed auto-hide panels may be unmapped and still reserve their reveal edge.
    let active = if managed {
        wm_state != Some(0) // ICCCM WithdrawnState.
    } else {
        override_redirect && map_state == xproto::MapState::VIEWABLE
    };
    active
        && match (desktop, current_desktop) {
            (Some(desktop), Some(current)) => desktop == u32::MAX || desktop == current,
            _ => true,
        }
}

fn window_strut(
    conn: &RustConnection,
    window: Window,
    managed: bool,
    current_desktop: Option<u32>,
    root_width: u32,
    root_height: u32,
) -> Result<Option<Strut>, WindowSystemError> {
    let attributes = conn
        .get_window_attributes(window)
        .map_err(|error| {
            WindowSystemError::Platform(format!("failed to query strut window: {error}"))
        })?
        .reply()
        .map_err(|error| window_reply_error(window, "query strut window", error))?;
    if !managed
        && (!attributes.override_redirect || attributes.map_state != xproto::MapState::VIEWABLE)
    {
        return Ok(None);
    }
    let wm_state = if managed {
        property_values(conn, window, "WM_STATE", AtomEnum::ANY, 2)?
            .first()
            .copied()
    } else {
        None
    };
    let desktop = property_values(conn, window, "_NET_WM_DESKTOP", AtomEnum::CARDINAL, 1)?;
    if !strut_window_is_eligible(
        managed,
        attributes.override_redirect,
        attributes.map_state,
        wm_state,
        desktop.first().copied(),
        current_desktop,
    ) {
        return Ok(None);
    }
    let partial = property_values(
        conn,
        window,
        "_NET_WM_STRUT_PARTIAL",
        AtomEnum::CARDINAL,
        12,
    )?;
    let values = if partial.len() == 12 {
        partial
    } else {
        property_values(conn, window, "_NET_WM_STRUT", AtomEnum::CARDINAL, 4)?
    };
    Ok(Strut::from_values(&values, root_width, root_height))
}

fn usable_area(bounds: Rect, root_width: u32, root_height: u32, struts: &[Strut]) -> Rect {
    let x = i64::from(bounds.x);
    let y = i64::from(bounds.y);
    let right = x + i64::from(bounds.width);
    let bottom = y + i64::from(bounds.height);
    let (mut left_edge, mut top_edge, mut right_edge, mut bottom_edge) = (x, y, right, bottom);
    let overlaps = |start: u32, end: u32, low: i64, high: i64| {
        start <= end && i64::from(start) < high && i64::from(end) >= low
    };
    for strut in struts {
        let [left, reserved_right, top, reserved_bottom] = strut.edges;
        let [ly0, ly1, ry0, ry1, tx0, tx1, bx0, bx1] = strut.ranges;
        if left > 0 && overlaps(ly0, ly1, y, bottom) {
            left_edge = left_edge.max(i64::from(left).clamp(x, right));
        }
        if reserved_right > 0 && overlaps(ry0, ry1, y, bottom) {
            right_edge =
                right_edge.min((i64::from(root_width) - i64::from(reserved_right)).clamp(x, right));
        }
        if top > 0 && overlaps(tx0, tx1, x, right) {
            top_edge = top_edge.max(i64::from(top).clamp(y, bottom));
        }
        if reserved_bottom > 0 && overlaps(bx0, bx1, x, right) {
            bottom_edge = bottom_edge
                .min((i64::from(root_height) - i64::from(reserved_bottom)).clamp(y, bottom));
        }
    }
    Rect::new(
        left_edge as i32,
        top_edge as i32,
        (right_edge - left_edge).max(0) as u32,
        (bottom_edge - top_edge).max(0) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x11_gtk_shadow_is_excluded_from_observed_and_requested_frames() {
        let target = Rect::new(0, 0, 960, 1080);
        let extents = FrameExtents {
            wm: [2, 3, 24, 4],
            gtk: [8, 12, 10, 16],
        };
        assert_eq!(
            extents.configure_rect(target).unwrap(),
            Rect::new(-8, -10, 975, 1078)
        );
        // The WM places the X client inside its frame by adding its left and top decorations.
        assert_eq!(
            extents.visible_frame(Rect::new(-6, 14, 975, 1078)).unwrap(),
            target
        );
        assert!(extents.visible_frame(Rect::new(0, 0, 15, 10)).is_err());
    }

    #[test]
    fn x11_placement_waits_for_the_identified_frame_and_keeps_constraints() {
        let before = Rect::new(100, 100, 800, 600);
        let target = Rect::new(0, 0, 960, 1080);
        let constrained = Rect::new(0, 0, 1200, 1080);
        let mut frames = [before, constrained, target].into_iter();
        assert_eq!(
            observe_placement(before, target, || Ok(frames.next().unwrap()), || true),
            Ok(())
        );
        let mut frames = [before, constrained, constrained].into_iter();
        let mut waits = [true, true, false].into_iter();
        assert!(matches!(
            observe_placement(
                before,
                target,
                || Ok(frames.next().unwrap()),
                || waits.next().unwrap()
            ),
            Err(WindowSystemError::PartialMove { observed, .. }) if observed == constrained
        ));
        let one_pixel_short = Rect::new(0, 0, 959, 1080);
        assert!(matches!(
            observe_placement(before, target, || Ok(one_pixel_short), || false),
            Err(WindowSystemError::PartialMove { observed, .. }) if observed == one_pixel_short
        ));
        assert!(matches!(
            observe_placement(before, target, || Ok(before), || false),
            Err(WindowSystemError::Platform(_))
        ));
        let gone = WindowSystemError::WindowGone(WindowId::new("123"));
        assert_eq!(
            observe_placement(before, target, || Err(gone.clone()), || false),
            Err(gone)
        );
        assert_eq!(
            observe_placement(before, before, || Ok(before), || false),
            Ok(())
        );
    }

    #[test]
    fn x11_constrained_observation_keeps_restore_history() {
        use crate::window_system::FakeWindowSystem;
        use crate::{Action, ExecuteActionError, WindowHistory, execute_action};
        use std::collections::BTreeMap;

        let original = Rect::new(100, 100, 800, 600);
        let requested = Rect::new(0, 0, 960, 1080);
        let constrained = Rect::new(0, 0, 1200, 1080);
        let mut system = FakeWindowSystem::with_focus(original);
        system.move_error =
            observe_placement(original, requested, || Ok(constrained), || false).err();
        let mut history = WindowHistory::default();
        assert!(matches!(
            execute_action(
                &Action::MoveToZone { zone: "left-half".to_string() },
                &BTreeMap::new(),
                &mut history,
                &mut system,
            ),
            Err(ExecuteActionError::WindowSystem(WindowSystemError::PartialMove {
                observed, ..
            })) if observed == constrained
        ));
        system.move_error = None;
        execute_action(
            &Action::Restore {},
            &BTreeMap::new(),
            &mut history,
            &mut system,
        )
        .unwrap();
        assert_eq!(system.focused_window().unwrap().unwrap().geometry, original);
    }

    #[test]
    fn x11_struts_follow_managed_lifetime_and_current_desktop_not_visibility() {
        use xproto::MapState;

        let eligible = |managed, override_redirect, map_state, wm_state, desktop| {
            strut_window_is_eligible(
                managed,
                override_redirect,
                map_state,
                wm_state,
                desktop,
                Some(2),
            )
        };
        assert!(!eligible(false, false, MapState::VIEWABLE, None, None));
        assert!(!eligible(false, false, MapState::UNMAPPED, Some(0), None));
        assert!(!eligible(true, false, MapState::UNMAPPED, Some(0), None));
        assert!(eligible(false, true, MapState::VIEWABLE, None, None));
        assert!(!eligible(false, true, MapState::UNMAPPED, None, None));
        assert!(eligible(true, false, MapState::UNMAPPED, Some(1), Some(2)));
        assert!(eligible(
            true,
            false,
            MapState::UNMAPPED,
            Some(3),
            Some(u32::MAX)
        ));
        assert!(!eligible(true, false, MapState::VIEWABLE, Some(1), Some(1)));
        assert!(!eligible(false, true, MapState::VIEWABLE, None, Some(1)));
        assert!(eligible(true, false, MapState::VIEWABLE, None, None));

        let struts: Vec<_> = [
            (false, Some(2), 70),
            (true, Some(1), 60),
            (true, Some(2), 2),
        ]
        .into_iter()
        .filter(|(managed, desktop, _)| {
            eligible(*managed, false, MapState::UNMAPPED, Some(1), *desktop)
        })
        .map(|(_, _, top)| Strut::from_values(&[0, 0, top, 0], 1920, 1080).unwrap())
        .collect();
        assert_eq!(
            usable_area(Rect::new(0, 0, 1920, 1080), 1920, 1080, &struts),
            Rect::new(0, 2, 1920, 1078)
        );
    }

    #[test]
    fn fixed_size_requires_both_valid_minimum_and_maximum_hints() {
        for (flags, minimum, maximum, expected) in [
            (48, [720, 480], [720, 480], true),
            (16, [720, 480], [720, 480], false),
            (32, [720, 480], [720, 480], false),
            (48, [720, 480], [800, 480], false),
            (48, [720, 480], [720, 600], false),
            (48, [0, 480], [0, 480], false),
        ] {
            let hints = [
                flags, 0, 0, 0, 0, minimum[0], minimum[1], maximum[0], maximum[1],
            ];
            assert_eq!(is_fixed_size(&hints), expected);
            assert!(!is_fixed_size(&hints[..8]));
        }
    }

    #[test]
    fn x11_partial_panel_only_reserves_its_monitor() {
        let strut =
            Strut::from_values(&[0, 0, 30, 0, 0, 0, 0, 0, 0, 1919, 0, 0], 3520, 1080).unwrap();
        assert_eq!(
            usable_area(Rect::new(0, 0, 1920, 1080), 3520, 1080, &[strut]),
            Rect::new(0, 30, 1920, 1050)
        );
        assert_eq!(
            usable_area(Rect::new(1920, 0, 1600, 900), 3520, 1080, &[strut]),
            Rect::new(1920, 0, 1600, 900)
        );
    }

    #[test]
    fn x11_bottom_strut_is_relative_to_root_not_shorter_monitor() {
        let strut =
            Strut::from_values(&[0, 0, 0, 210, 0, 0, 0, 0, 0, 0, 1920, 3519], 3520, 1080).unwrap();
        assert_eq!(
            usable_area(Rect::new(1920, 0, 1600, 900), 3520, 1080, &[strut]),
            Rect::new(1920, 0, 1600, 870)
        );
        assert_eq!(
            usable_area(Rect::new(0, 0, 1920, 1080), 3520, 1080, &[strut]),
            Rect::new(0, 0, 1920, 1080)
        );
    }

    #[test]
    fn x11_legacy_struts_and_multiple_panels_use_maximum_not_sum() {
        let struts = [
            Strut::from_values(&[40, 0, 20, 0], 3520, 1080).unwrap(),
            Strut::from_values(&[0, 0, 30, 0], 3520, 1080).unwrap(),
        ];
        assert_eq!(
            usable_area(Rect::new(0, 0, 1920, 1080), 3520, 1080, &struts),
            Rect::new(40, 30, 1880, 1050)
        );
        assert_eq!(
            usable_area(Rect::new(1920, 0, 1600, 900), 3520, 1080, &struts),
            Rect::new(1920, 30, 1600, 870)
        );
    }

    #[test]
    fn x11_vertical_layout_ranges_are_inclusive_and_clip_to_monitor() {
        let strut =
            Strut::from_values(&[25, 0, 0, 0, 900, 1799, 0, 0, 0, 0, 0, 0], 1600, 1800).unwrap();
        assert_eq!(
            usable_area(Rect::new(0, 0, 1600, 900), 1600, 1800, &[strut]),
            Rect::new(0, 0, 1600, 900)
        );
        assert_eq!(
            usable_area(Rect::new(0, 900, 1600, 900), 1600, 1800, &[strut]),
            Rect::new(25, 900, 1575, 900)
        );
        let huge = Strut::from_values(&[2000, 0, 0, 0], 1600, 1800).unwrap();
        assert_eq!(
            usable_area(Rect::new(0, 0, 1600, 900), 1600, 1800, &[huge]),
            Rect::new(1600, 0, 0, 900)
        );
        assert!(Strut::from_values(&[1, 2, 3], 1600, 1800).is_none());
    }
}

#[cfg(test)]
#[test]
fn x11_frame_target_keeps_decoration_space_and_rejects_empty_content() {
    let extents = FrameExtents {
        wm: [2, 2, 24, 2],
        gtk: [0; 4],
    };
    let rect = extents.configure_rect(Rect::new(50, 60, 800, 600)).unwrap();
    assert_eq!((rect.width, rect.height), (796, 574));
    assert!(extents.configure_rect(Rect::new(0, 0, 4, 600)).is_err());
    assert!(extents.configure_rect(Rect::new(0, 0, 800, 25)).is_err());
}
