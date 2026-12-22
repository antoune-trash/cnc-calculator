use super::*;
use crate::geometry::{Camera, Model};
use glam::{Quat, Vec2, Vec3};
use gpui_component::ElementExt;
use std::{
    cell::{Cell, RefCell},
    f32::consts::{FRAC_PI_2 as Q, PI},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Instant,
};

type Frame = (Camera, u32, u32, bool, Arc<RenderImage>);
#[derive(Default)]
pub(super) struct Viewer {
    model: Option<Arc<Model>>,
    name: String,
    loading: bool,
    error: String,
    camera: Camera,
    drag: Option<(Vec2, bool)>,
    started: Option<Instant>,
    cache: Rc<RefCell<Option<Frame>>>,
    center: Rc<Cell<Vec2>>,
}
const VIEWS: [&str; 7] = [
    "Изометрия",
    "Сверху",
    "Спереди",
    "Справа",
    "Снизу",
    "Сзади",
    "Слева",
];
fn view(i: usize) -> Quat {
    match i {
        1 => Quat::IDENTITY,
        2 => Quat::from_rotation_x(-Q),
        3 => view(2) * Quat::from_rotation_z(-Q),
        4 => Quat::from_rotation_x(PI),
        5 => view(2) * Quat::from_rotation_z(PI),
        6 => view(2) * Quat::from_rotation_z(Q),
        _ => Quat::from_rotation_x(-0.95532) * Quat::from_rotation_z(-PI / 4.),
    }
}
fn xy(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.into(), p.y.into())
}
impl Calc {
    pub(super) fn load_model(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "dxf" | "stl" | "step" | "stp") {
            self.show_notice("Поддерживаются STL, STEP, STP и DXF", cx);
            return;
        }
        if self.viewer.loading {
            return;
        }
        let Some(index) = EXTENSIONS.iter().position(|e| e.id == "viewer") else {
            return;
        };
        if self.hidden.iter().any(|id| id == "viewer") {
            let mut next = self.hidden.clone();
            next.retain(|id| id != "viewer");
            if let Err(e) = storage::save_hidden(&storage::directory(), next.clone()) {
                self.show_notice(e, cx);
                return;
            }
            self.hidden = next;
            self.motion.extension = Some((index, Instant::now()));
        }
        self.page = Page::Extension(index);
        self.viewer.loading = true;
        self.viewer.error.clear();
        self.viewer.drag = None;
        cx.notify();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let job = cx
            .background_executor()
            .spawn(async move { Model::load(&path) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                let v = &mut s.viewer;
                v.loading = false;
                match result {
                    Ok(model) => {
                        v.camera = Camera {
                            rotation: if model.faces.is_empty() {
                                view(1)
                            } else {
                                view(0)
                            },
                            ..Default::default()
                        };
                        if let Some(frame) = v.cache.borrow_mut().as_mut() {
                            frame.1 = 0;
                        }
                        v.name = name;
                        v.model = Some(Arc::new(model));
                        v.started = Some(Instant::now());
                    }
                    Err(err) => v.error = format!("Не удалось открыть {name} · {err}"),
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn open_file(&mut self, cx: &mut Context<Self>) {
        let pick = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Открыть файл".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = pick.await;
            let _ = this.update(cx, |s, cx| match result {
                Ok(Ok(Some(files))) => {
                    if let Some(file) = files.into_iter().next() {
                        s.load_model(file, cx)
                    }
                }
                Ok(Err(e)) => s.show_notice(e.to_string(), cx),
                _ => (),
            });
        })
        .detach();
    }
}
impl Viewer {
    fn orient(&mut self, i: usize) {
        self.camera = Camera {
            rotation: view(i),
            ..Default::default()
        };
        self.started = Some(Instant::now());
    }
}
fn cube(rotation: Quat, side: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let mut path = PathBuilder::stroke(px(1.5));
            let point3 = |v: Vec3| {
                let v = rotation * v * side * 0.28;
                point(b.center().x + px(v.x), b.center().y - px(v.y))
            };
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                let u = Vec3::new(axis.z, axis.x, axis.y);
                let v = axis.cross(u);
                for a in [-1., 1.] {
                    for b in [-1., 1.] {
                        let base = u * a + v * b;
                        if (rotation * (a * u)).z >= 0. || (rotation * (b * v)).z >= 0. {
                            path.move_to(point3(base - axis));
                            path.line_to(point3(base + axis));
                        }
                    }
                }
            }
            if let Ok(p) = path.build() {
                window.paint_path(p, palette(BLUE));
            }
        },
    )
    .size(px(side))
}
// Intersect the viewing ray with the six planes of the orientation cube.
fn face_view(rotation: Quat, offset: Vec2) -> usize {
    let ray = rotation.inverse() * Vec3::Z;
    let origin = rotation.inverse() * Vec3::new(offset.x, -offset.y, 0.) / (56. * 0.28);
    let mut best = f32::INFINITY;
    let mut selected = 0;
    for (i, n) in [
        Vec3::Z,
        Vec3::NEG_Y,
        Vec3::X,
        Vec3::NEG_Z,
        Vec3::Y,
        Vec3::NEG_X,
    ]
    .into_iter()
    .enumerate()
    {
        let dot = n.dot(ray);
        if dot > 0.0001 {
            let t = (1. - n.dot(origin)) / dot;
            if t < best {
                best = t;
                selected = i + 1;
            }
        }
    }
    if (origin + ray * best).abs().max_element() > 1.01 {
        0
    } else {
        selected
    }
}
pub(super) fn tab_icon() -> impl IntoElement {
    cube(view(0), 16.)
}
pub(super) fn render(s: &Calc, width: Pixels, cx: &mut Context<Calc>) -> AnyElement {
    let v = &s.viewer;
    let picker = |id: &'static str| {
        Button::new(id)
            .small()
            .label("Открыть файл")
            .icon(IconName::FolderOpen)
            .on_click(cx.listener(|s, _, _, cx| s.open_file(cx)))
    };
    let mut panel = col().size_full().p_3();
    let mut bar = row().flex_wrap().child(heading("Просмотрщик 2D/3D"));
    let dragging = cx.has_active_drag();
    let body = if let Some(model) = &v.model {
        let flat = model.faces.is_empty();
        let entity = cx.entity().downgrade();
        bar = bar
            .child(picker("open-cad"))
            .child(
                Button::new("fit-cad")
                    .small()
                    .label("Вписать")
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.viewer.camera.zoom = 1.;
                        s.viewer.camera.pan = Vec2::ZERO;
                        s.viewer.started = Some(Instant::now());
                        cx.notify()
                    })),
            )
            .when(!flat, |d| {
                d.child(
                    Button::new("cad-view")
                        .small()
                        .label("Вид")
                        .icon(IconName::ChevronsUpDown)
                        .dropdown_menu(move |mut menu, _, _| {
                            for (i, title) in VIEWS.iter().enumerate() {
                                let entity = entity.clone();
                                menu = menu.item(PopupMenuItem::new(*title).on_click(
                                    move |_, _, cx| {
                                        let _ = entity.update(cx, |s, cx| {
                                            s.viewer.orient(i);
                                            cx.notify()
                                        });
                                    },
                                ));
                            }
                            menu
                        }),
                )
            });
        let size = model.size;
        let dims = if flat {
            format!("{:.2} × {:.2} {}", size.x, size.y, model.units)
        } else {
            format!(
                "{:.2} × {:.2} × {:.2} {}",
                size.x, size.y, size.z, model.units
            )
        };
        panel = panel.child(bar).child(
            row()
                .child(div().min_w_0().flex_1().truncate().child(v.name.clone()))
                .child(label(dims)),
        );
        if model.skipped > 0 {
            panel = panel.child(
                label(format!("Пропущено объектов DXF: {}", model.skipped))
                    .text_color(palette(0xf1bd7b)),
            );
        }
        let cache = v.cache.clone();
        let center = v.center.clone();
        let model = model.clone();
        let camera = v.camera;
        let started = v.started;
        let light = palette(BG).r > 0.5;
        let cube_center = Rc::new(Cell::new(Vec2::ZERO));
        let pivot = cube_center.clone();
        let drawing = canvas(
            |_, _, _| (),
            move |b, _, w, _| {
                center.set(xy(b.center()));
                let dims = xy(point(b.size.width, b.size.height));
                if dims.min_element() < 1. {
                    return;
                }
                let scale = (1600. / dims.max_element()).min(1.);
                let (width, height) = (
                    (dims.x * scale).max(1.) as u32,
                    (dims.y * scale).max(1.) as u32,
                );
                let mut cache = cache.borrow_mut();
                if !cache.as_ref().is_some_and(|(cam, x, y, l, _)| {
                    (*cam, *x, *y, *l) == (camera, width, height, light)
                }) {
                    if let Some((_, _, _, _, image)) = cache.take() {
                        let _ = w.drop_image(image);
                    }
                    let mut cam = camera;
                    cam.pan *= scale;
                    let frame = model.raster(cam, width, height, light);
                    *cache = Some((
                        camera,
                        width,
                        height,
                        light,
                        Arc::new(RenderImage::new([image::Frame::new(frame)])),
                    ));
                }
                let t = started.map_or(1., |s| (s.elapsed().as_secs_f32() / 0.26).min(1.));
                if t < 1. {
                    w.request_animation_frame()
                }
                let r = 0.1 * (1. - t).powi(3);
                let dest = Bounds::new(
                    b.origin + point(b.size.width * r, b.size.height * r),
                    gpui::size(b.size.width * (1. - 2. * r), b.size.height * (1. - 2. * r)),
                );
                let _ = w.paint_image(
                    dest,
                    dest,
                    Corners::default(),
                    cache.as_ref().unwrap().4.clone(),
                    0,
                    false,
                );
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        div()
            .id("cad-stage")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(palette(PANEL))
            .child(drawing)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, _| {
                    s.viewer.drag = Some((xy(e.position), flat))
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, e: &MouseDownEvent, _, _| {
                    s.viewer.drag = Some((xy(e.position), true))
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button.is_none() {
                    s.viewer.drag = None;
                    return;
                }
                if let Some((prev, pan)) = s.viewer.drag {
                    let pos = xy(e.position);
                    let delta = pos - prev;
                    s.viewer.drag = Some((pos, pan));
                    let cam = &mut s.viewer.camera;
                    if pan {
                        cam.pan += delta
                    } else {
                        cam.rotation = (Quat::from_rotation_y(delta.x * 0.009)
                            * Quat::from_rotation_x(delta.y * 0.009)
                            * cam.rotation)
                            .normalize()
                    }
                    cx.notify()
                }
            }))
            .on_scroll(cx.listener(|s, e: &ScrollEvent, w, cx| {
                let delta = f32::from(e.delta.pixel_delta(w.line_height()).y);
                let cam = &mut s.viewer.camera;
                let zoom = (cam.zoom * (delta * 0.005).exp()).clamp(0.03, 100.);
                let focus = xy(e.position) - s.viewer.center.get();
                cam.pan = focus + (cam.pan - focus) * (zoom / cam.zoom);
                cam.zoom = zoom;
                cx.notify()
            }))
            .when(!flat, |d| {
                d.child(
                    div()
                        .id("orientation")
                        .absolute()
                        .top_2()
                        .right_2()
                        .cursor_pointer()
                        .occlude()
                        .on_prepaint(move |b, _, _| pivot.set(xy(b.center())))
                        .child(cube(camera.rotation, 56.))
                        .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                            s.viewer.orient(face_view(
                                camera.rotation,
                                xy(e.position()) - cube_center.get(),
                            ));
                            cx.notify()
                        })),
                )
            })
            .into_any_element()
    } else {
        panel = panel.child(bar);
        col()
            .flex_1()
            .relative()
            .items_center()
            .justify_center()
            .bg(palette(PANEL))
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(6.), px(6.)]);
                        let a = b.origin;
                        let z = b.bottom_right();
                        path.add_polygon(&[a, point(z.x, a.y), z, point(a.x, z.y)], true);
                        if let Ok(p) = path.build() {
                            window.paint_path(p, palette(if dragging { BLUE } else { LINE }));
                        }
                    },
                )
                .absolute()
                .inset_3(),
            )
            .child(
                div()
                    .size(px(92.))
                    .flex()
                    .justify_center()
                    .items_center()
                    .when(!dragging, |d| d.child(cube(view(0), 72.)))
                    .when(dragging, |d| {
                        d.child(div().with_animation(
                            "drop-cube",
                            Animation::new(Duration::from_millis(240)),
                            |el, t| {
                                el.child(cube(
                                    view(0) * Quat::from_rotation_z(t * 0.55),
                                    72. + 14. * t,
                                ))
                            },
                        ))
                    }),
            )
            .child(heading("Перетащите файл сюда"))
            .child(label("STEP · STP · STL · DXF"))
            .child(picker("pick-cad"))
            .into_any_element()
    };
    panel
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .border_1()
                .rounded_md()
                .border_color(palette(if dragging { BLUE } else { LINE }))
                .drag_over::<ExternalPaths>(|d, _, _, _| d.border_color(palette(BLUE)))
                .child(body),
        )
        .when(v.loading, |d| d.child(label("Загрузка модели…")))
        .when(!v.error.is_empty(), |d| {
            d.child(label(v.error.clone()).text_color(palette(0xf1bd7b)))
        })
        .when(v.model.is_some() && width > px(450.), |d| {
            d.child(label(if v.model.as_ref().unwrap().faces.is_empty() {
                "ЛКМ · перемещение    Колесо · масштаб"
            } else {
                "ЛКМ · вращение    ПКМ · перемещение    Колесо · масштаб"
            }))
        })
        .into_any_element()
}
