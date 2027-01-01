use super::*;
use gpui_component::{Theme, ThemeMode, scroll::ScrollbarMode};
use std::{cell::Cell, f32::consts::TAU, rc::Rc, sync::Arc, time::Instant};

thread_local! {static LIGHT:Cell<bool>=const{Cell::new(false)};}
pub(super) fn palette(color: u32) -> Rgba {
    if !LIGHT.get() {
        return rgb(color);
    }
    rgb(match color {
        BG => 0xf2f4f7,
        PANEL => 0xffffff,
        LINE => 0xd5dbe3,
        MUTED => 0x536273,
        BLUE => 0x116caa,
        MINT => 0x08745d,
        0xd8d8d3 => 0x202935,
        0x40434b => 0xbac5d1,
        0x303236 => 0xe7ebf0,
        0x404247 => 0xcbd3dc,
        0x15181e => 0xffffff,
        0x181b21 => 0xf7f9fc,
        0x252930 | 0x383e4a | 0x3c3e42 => 0xe4ecf5,
        0x34363b | 0x243750 | 0x222630 => 0xd7e9f9,
        0x282b30 | 0x2a2d34 | 0x21232b | 0x292d36 => 0xeff3f8,
        0x343b46 => 0xc6ced9,
        0x123850 => 0xd4eaff,
        0x16496d => 0xbaddff,
        0x83ceff => 0x075788,
        0xf1bd7b | 0xf4bd74 | 0xff922b => 0x99520b,
        0xb59af6 => 0x7650b6,
        0xf08992 => 0xb9364b,
        0x24baff => 0x0079bf,
        0x43df70 => 0x138536,
        0xffd028 => 0xb27b00,
        0xb06aff => 0x8739d1,
        0xff584e => 0xd32f25,
        _ => color,
    })
}
pub(crate) fn apply(light: bool, cx: &mut App) {
    LIGHT.set(light);
    Theme::change(
        if light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
    Theme::set_scrollbar_mode(ScrollbarMode::Always, cx);
    Theme::update(cx, |t| {
        t.font_size = px(14.);
        t.radius = px(4.);
        t.focus_ring = false;
        let c = &mut t.colors;
        c.background = palette(BG).into();
        c.foreground = palette(0xd8d8d3).into();
        c.input = palette(0x40434b).into();
        c.border = palette(LINE).into();
        c.ring = palette(BLUE).into();
        c.popover = palette(PANEL).into();
        c.popover_foreground = c.foreground;
        c.accent = palette(0x3c3e42).into();
        c.accent_foreground = c.foreground;
        c.secondary = palette(0x21232B).into();
        c.secondary_foreground = c.foreground;
        c.secondary_hover = c.accent;
        c.primary = palette(0x123850).into();
        c.primary_hover = palette(0x16496d).into();
        c.primary_foreground = palette(0x83ceff).into();
        c.title_bar = palette(0x303236).into();
        c.title_bar_border = palette(0x404247).into();
        t.tokens.accordion = Hsla::from(palette(PANEL)).into();
        t.tokens.button_secondary.background = palette(0x292d36).into();
        t.tokens.button_secondary_hover.background = palette(0x383e4a).into();
        t.tokens.button_secondary_active.background = palette(0x222630).into();
        t.tokens.switch_thumb = Hsla::from(rgb(0xfafafa)).into();
    });
}

#[derive(Default)]
pub(super) struct Appearance {
    center: Rc<Cell<Point<Pixels>>>,
    start: Option<Instant>,
    previous: Option<Arc<RenderImage>>,
    hover: bool,
    hover_start: Option<Instant>,
}
fn ease(t: f32) -> f32 {
    let p = t.clamp(0., 1.);
    p * p * (3. - 2. * p)
}
impl Appearance {
    fn progress(&self) -> f32 {
        self.start
            .map_or(1., |s| ease(s.elapsed().as_secs_f32() / 0.4))
    }
    pub(super) fn transition(&mut self, window: &mut Window) -> Option<AnyElement> {
        let t = self.progress();
        if t >= 1. {
            self.start = None;
            if let Some(image) = self.previous.take() {
                let _ = window.drop_image(image);
            }
            return None;
        }
        window.request_animation_frame();
        let old = self.previous.clone()?;
        let origin = self.center.get();
        Some(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let x = f32::from(origin.x);
                    let y = f32::from(origin.y);
                    let width = f32::from(bounds.size.width);
                    let height = f32::from(bounds.size.height);
                    let radius = x.max(width - x).hypot(y.max(height - y)) * t;
                    // Clip the previous frame to the outside of the expanding disk.
                    // Each strip samples the same cached image, without copying pixel data.
                    let mut paint = |left: f32, top: f32, w: f32, h: f32| {
                        if w > 0. && h > 0. {
                            let clip = Bounds::new(point(px(left), px(top)), size(px(w), px(h)));
                            let _ = window.paint_image(
                                clip,
                                bounds,
                                Corners::default(),
                                old.clone(),
                                0,
                                false,
                            );
                        }
                    };
                    let bottom = (y + radius).min(height);
                    let mut top = (y - radius).max(0.);
                    paint(0., 0., width, top);
                    while top < bottom {
                        let h = (bottom - top).min(1.);
                        let dy = top + h * 0.5 - y;
                        let dx = (radius * radius - dy * dy).max(0.).sqrt();
                        paint(0., top, x - dx, h);
                        paint(x + dx, top, width - x - dx, h);
                        top += h;
                    }
                    paint(0., bottom, width, height - bottom);
                },
            )
            .absolute()
            .inset_0()
            .size_full()
            .into_any_element(),
        )
    }
}
impl Calc {
    pub(super) fn theme_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let center = self.appearance.center.clone();
        let t = self.appearance.progress();
        let moon = if LIGHT.get() { t } else { 1. - t };
        let hover = self.appearance.hover;
        let since = self.appearance.hover_start;
        let icon = canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let c = b.center();
                center.set(c);
                let p = since.map_or(1., |s| ease(s.elapsed().as_secs_f32() / 0.14));
                if p < 1. {
                    window.request_animation_frame()
                }
                let scale = 1. + 0.12 * if hover { p } else { 1. - p };
                let at = |x: f32, y: f32| point(c.x + px(x * scale), c.y + px(y * scale));
                let mut path = PathBuilder::stroke(px(1.45));
                let radius = 3.55 + 4.05 * moon;
                // Keep the larger arc round and reflect the shorter arc across its chord.
                let angle = TAU * 0.185;
                let rot = -TAU / 8. + (1. - moon) * 1.1;
                let polar = |u: f32, r: f32| at(r * (rot + u).cos(), r * (rot + u).sin());
                path.move_to(polar(angle, radius));
                for i in 1..=36 {
                    path.line_to(polar(angle + (TAU - 2. * angle) * i as f32 / 36., radius));
                }
                for i in 1..=36 {
                    let u = angle * (i as f32 / 18. - 1.);
                    let x = radius * (u.cos() + 2. * moon * (angle.cos() - u.cos()));
                    let y = radius * u.sin();
                    path.line_to(at(
                        x * rot.cos() - y * rot.sin(),
                        x * rot.sin() + y * rot.cos(),
                    ));
                }
                path.close();
                if moon < 0.7 {
                    for i in 0..8 {
                        let a = TAU * i as f32 / 8.;
                        path.move_to(polar(a, 6. + moon * 2.));
                        path.line_to(polar(a, 8. - moon * 0.85));
                    }
                }
                if let Ok(p) = path.build() {
                    window.paint_path(p, palette(if hover { BLUE } else { 0xd8d8d3 }));
                }
            },
        )
        .size(px(19.));
        div()
            .id("theme-hover")
            .on_hover(cx.listener(|s, inside: &bool, _, cx| {
                s.appearance.hover = *inside;
                s.appearance.hover_start = Some(Instant::now());
                cx.notify()
            }))
            .child(
                Button::new("theme-switch")
                    .small()
                    .ghost()
                    .size(px(26.))
                    .p_0()
                    .child(icon)
                    .tooltip("Сменить тему")
                    .on_click(cx.listener(|s, _, w, cx| {
                        if s.appearance.start.is_some() {
                            return;
                        }
                        let light = !LIGHT.get();
                        s.appearance.previous = w.render_to_image().ok().map(|mut frame| {
                            for pixel in frame.pixels_mut() {
                                pixel.0.swap(0, 2);
                            }
                            Arc::new(RenderImage::new([image::Frame::new(frame)]))
                        });
                        apply(light, cx);
                        s.appearance.start = Some(Instant::now());
                        if let Err(e) = storage::save_theme(light) {
                            s.show_notice(format!("Не удалось сохранить тему · {e}"), cx);
                        }
                        cx.notify()
                    })),
            )
    }
}
