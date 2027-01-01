use glam::{Affine2, Vec2, Vec3 as V};
use std::{f32::consts::TAU, fs::File, io::BufReader, path::Path};
#[derive(Default)]
pub struct Model {
    pub faces: Vec<[V; 3]>,
    pub lines: Vec<[V; 2]>,
    pub size: V,
    pub skipped: usize,
    pub units: &'static str,
}
impl Model {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut model = Self::default();
        let file = File::open(path).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() > 256 * 1024 * 1024 {
            return Err("Файл больше 256 МБ".into());
        }
        let mut reader = BufReader::new(file);
        match path
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "stl" => {
                model.units = "ед. STL";
                for tri in stl_io::create_stl_reader(&mut reader).map_err(|e| e.to_string())? {
                    let tri = tri.map_err(|e| e.to_string())?;
                    model
                        .faces
                        .push(tri.vertices.map(|p| V::new(p[0], p[1], p[2])));
                }
            }
            "step" | "stp" => {
                model.units = "мм";
                let solids = cadrum::Solid::read_step(&mut reader, Default::default())
                    .map_err(|e| e.to_string())?;
                let mesh =
                    cadrum::Solid::mesh(&solids, Default::default()).map_err(|e| e.to_string())?;
                for f in mesh.indices.chunks_exact(3) {
                    model.faces.push([f[0], f[1], f[2]].map(|i| {
                        let v = mesh.vertices[i];
                        V::new(v.x as f32, v.y as f32, v.z as f32)
                    }));
                }
            }
            "dxf" => {
                let drawing = dxf::Drawing::load(&mut reader).map_err(|e| e.to_string())?;
                model.units = match drawing.header.default_drawing_units as i32 {
                    4 => "мм",
                    1 => "дюйм",
                    5 => "см",
                    6 => "м",
                    _ => "ед. DXF",
                };
                let mut budget = 500000;
                for entity in drawing.entities() {
                    model.entity(&drawing, entity, Affine2::IDENTITY, 0, &mut budget)?;
                }
            }
            _ => return Err("Поддерживаются STL, STEP, STP и DXF".into()),
        }
        let mut low = V::splat(f32::INFINITY);
        let mut high = -low;
        for p in model
            .faces
            .iter()
            .flatten()
            .chain(model.lines.iter().flatten())
        {
            if !p.is_finite() {
                return Err("Недопустимые координаты".into());
            }
            low = low.min(*p);
            high = high.max(*p);
        }
        model.size = high - low;
        if !model.size.is_finite() || model.size.max_element() <= 0. {
            return Err("Нет геометрии для просмотра".into());
        }
        let center = low + model.size * 0.5;
        for p in model
            .faces
            .iter_mut()
            .flatten()
            .chain(model.lines.iter_mut().flatten())
        {
            *p -= center;
        }
        Ok(model)
    }
    fn entity(
        &mut self,
        d: &dxf::Drawing,
        e: &dxf::entities::Entity,
        m: Affine2,
        depth: u8,
        budget: &mut usize,
    ) -> Result<(), String> {
        use dxf::entities::EntityType::*;
        if depth > 16 || *budget == 0 || self.lines.len() > 2000000 {
            return Err("Слишком сложный DXF".into());
        }
        *budget -= 1;
        let xy = |p: &dxf::Point| Vec2::new(p.x as f32, p.y as f32);
        let mut line = |a: Vec2, b: Vec2| {
            self.lines
                .push([a, b].map(|p| m.transform_point2(p).extend(0.)))
        };
        let curve = |line: &mut dyn FnMut(Vec2, Vec2),
                     center: Vec2,
                     u: Vec2,
                     v: Vec2,
                     start: f32,
                     sweep: f32| {
            let at = |t: f32| center + u * t.cos() + v * t.sin();
            let n = ((sweep.abs() * 32.).ceil() as usize).clamp(4, 512);
            let mut prev = at(start);
            for i in 1..=n {
                let next = at(start + sweep * i as f32 / n as f32);
                line(prev, next);
                prev = next;
            }
        };
        let span = |a: f32| {
            let t = a.rem_euclid(TAU);
            if t < 1e-6 { TAU } else { t }
        };
        match &e.specific {
            Line(l) => line(xy(&l.p1), xy(&l.p2)),
            Circle(c) => curve(
                &mut line,
                xy(&c.center),
                Vec2::X * c.radius as f32,
                Vec2::Y * c.radius as f32,
                0.,
                TAU,
            ),
            Arc(a) => curve(
                &mut line,
                xy(&a.center),
                Vec2::X * a.radius as f32,
                Vec2::Y * a.radius as f32,
                a.start_angle.to_radians() as f32,
                span((a.end_angle - a.start_angle).to_radians() as f32),
            ),
            Ellipse(a) => {
                let u = Vec2::new(a.major_axis.x as f32, a.major_axis.y as f32);
                curve(
                    &mut line,
                    xy(&a.center),
                    u,
                    u.perp() * a.minor_axis_ratio as f32,
                    a.start_parameter as f32,
                    span((a.end_parameter - a.start_parameter) as f32),
                )
            }
            LwPolyline(_) | Polyline(_) => {
                let (mut pts, closed): (Vec<_>, bool) = match &e.specific {
                    LwPolyline(p) => (
                        p.vertices
                            .iter()
                            .map(|v| (Vec2::new(v.x as f32, v.y as f32), v.bulge as f32))
                            .collect(),
                        p.is_closed(),
                    ),
                    Polyline(p) => (
                        p.vertices()
                            .map(|v| (xy(&v.location), v.bulge as f32))
                            .collect(),
                        p.is_closed(),
                    ),
                    _ => unreachable!(),
                };
                if closed && !pts.is_empty() {
                    pts.push(pts[0])
                }
                for pair in pts.windows(2) {
                    let (a, b) = pair[0];
                    let end = pair[1].0;
                    if b.abs() < 1e-6 {
                        line(a, end);
                        continue;
                    }
                    let c = (a + end) * 0.5 + (end - a).perp() * ((1. - b * b) / (4. * b));
                    let u = a - c;
                    curve(&mut line, c, u, u.perp(), 0., 4. * b.atan());
                }
            }
            Insert(i) => {
                if let Some(block) = d.blocks().find(|b| b.name == i.name) {
                    let transform =
                        m * Affine2::from_scale_angle_translation(
                            Vec2::new(i.x_scale_factor as f32, i.y_scale_factor as f32),
                            i.rotation.to_radians() as f32,
                            xy(&i.location),
                        ) * Affine2::from_translation(-xy(&block.base_point));
                    for child in &block.entities {
                        self.entity(d, child, transform, depth + 1, budget)?;
                    }
                } else {
                    self.skipped += 1
                }
            }
            _ => self.skipped += 1,
        }
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq)]
pub struct Camera {
    pub rotation: glam::Quat,
    pub zoom: f32,
    pub pan: Vec2,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            rotation: glam::Quat::IDENTITY,
            zoom: 1.,
            pan: Vec2::ZERO,
        }
    }
}
impl Model {
    pub fn raster(&self, cam: Camera, width: u32, height: u32, light: bool) -> image::RgbaImage {
        let (w, h) = (width as usize, height as usize);
        let mut pixels = image::RgbaImage::new(width, height);
        let mut depth = vec![f32::NEG_INFINITY; w * h];
        let center = Vec2::new(width as f32, height as f32) * 0.5;
        let half = self.size * 0.5;
        let extent = (cam.rotation * V::X).abs() * half.x
            + (cam.rotation * V::Y).abs() * half.y
            + (cam.rotation * V::Z).abs() * half.z;
        let k = (center.x / extent.x).min(center.y / extent.y) * 0.85 * cam.zoom;
        let project = |p: V| (cam.rotation * p) * V::new(k, -k, k) + (center + cam.pan).extend(0.);
        if !self.lines.is_empty() {
            let mut path = tiny_skia::PathBuilder::new();
            for &[a, b] in &self.lines {
                let (a, b) = (project(a), project(b));
                path.move_to(a.x, a.y);
                path.line_to(b.x, b.y);
            }
            if let Some(path) = path.finish() {
                let mut paint = tiny_skia::Paint::default();
                let [r, g, b] = if light {
                    [21, 97, 162]
                } else {
                    [115, 201, 255]
                };
                paint.set_color_rgba8(b, g, r, 255);
                let stroke = tiny_skia::Stroke {
                    width: 1.55,
                    ..Default::default()
                };
                let mut pix =
                    tiny_skia::PixmapMut::from_bytes(pixels.as_mut(), width, height).unwrap();
                pix.stroke_path(
                    &path,
                    &paint,
                    &stroke,
                    tiny_skia::Transform::identity(),
                    None,
                );
                for pixel in pixels.pixels_mut() {
                    if pixel[3] != 0 {
                        pixel.0 = [b, g, r, pixel[3]];
                    }
                }
            }
        }
        // Orthographic projection with a depth buffer, including overlapping solids.
        for face in &self.faces {
            let [a, b, c] = face.map(project);
            let normal = (b - a).cross(c - a);
            if normal.z.abs() < 1e-6 {
                continue;
            }
            let n = normal.normalize() * normal.z.signum();
            let tone = 0.46 + 0.48 * n.dot(V::new(-0.4, -0.65, 0.65)).max(0.) + 0.12 * n.z;
            let color = image::Rgba([
                (240. * tone) as u8,
                (186. * tone) as u8,
                (112. * tone) as u8,
                255,
            ]);
            let lo = a.min(b).min(c).max(V::ZERO);
            let hi = a.max(b).max(c).ceil();
            let u = (b - a).truncate();
            let v = (c - a).truncate();
            for y in lo.y as usize..(hi.y as usize).min(h) {
                for x in lo.x as usize..(hi.x as usize).min(w) {
                    let t = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                    let p = t.perp_dot(v) / normal.z;
                    let q = u.perp_dot(t) / normal.z;
                    if p < -0.00001 || q < -0.00001 || p + q > 1.00001 {
                        continue;
                    }
                    let z = a.z + p * (b.z - a.z) + q * (c.z - a.z);
                    if z > depth[y * w + x] {
                        depth[y * w + x] = z;
                        pixels.put_pixel(x as u32, y as u32, color);
                    }
                }
            }
        }
        pixels
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        let dir =
            std::path::PathBuf::from("target").join(format!("viewer-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stl = dir.join("triangle.STL");
        std::fs::write(&stl,"solid sample\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 20 0 0\nvertex 0 10 0\nendloop\nendfacet\nendsolid sample\n").unwrap();
        let dxf = dir.join("line.dxf");
        std::fs::write(&dxf,"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n20\n21\n10\n0\nENDSEC\n0\nEOF\n").unwrap();
        let step = dir.join("box.stp");
        let cube = cadrum::Solid::cube(cadrum::DVec3::ZERO, cadrum::DVec3::new(20., 10., 5.));
        cadrum::Solid::write_step(
            [&cube],
            &mut File::create(&step).unwrap(),
            Default::default(),
        )
        .unwrap();
        for path in [&dxf, &stl, &step] {
            let model = Model::load(path).unwrap();
            assert!(
                model
                    .size
                    .abs_diff_eq(V::new(20., 10., if path == &step { 5. } else { 0. }), 0.001)
            );
            assert!(
                model
                    .raster(Camera::default(), 120, 100, false)
                    .pixels()
                    .any(|p| p[3] > 0)
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
