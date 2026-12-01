use std::f32::consts::{PI, TAU};

use eframe::egui::{
    self, Color32, CursorIcon, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
    pos2, vec2,
};
use image::RgbaImage;

const DEFAULT_YAW: f32 = -0.39;
const DEFAULT_PITCH: f32 = 0.19;
const STAGE: Color32 = Color32::from_rgb(24, 29, 34);
const BORDER: Color32 = Color32::from_rgb(48, 59, 66);
const CAPE_SIZE: [u32; 3] = [10, 16, 1];

pub struct SkinPreview {
    yaw: f32,
    pitch: f32,
}

impl Default for SkinPreview {
    fn default() -> Self {
        Self {
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
        }
    }
}

impl SkinPreview {
    pub fn turn(&mut self) {
        self.yaw = (self.yaw + PI).rem_euclid(TAU);
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        height: f32,
        skin: Option<&RgbaImage>,
        cape: Option<&RgbaImage>,
        slim: bool,
    ) -> egui::Response {
        let size = vec2(ui.available_width().max(1.0), height.max(1.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        if response.double_clicked() {
            self.reset();
        }
        if response.dragged() {
            let movement = ui.input(|input| input.pointer.delta());
            self.yaw = (self.yaw + movement.x * 0.012).rem_euclid(TAU);
            self.pitch = (self.pitch - movement.y * 0.009).clamp(-0.55, 0.72);
        }
        let cursor = if response.dragged() {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Grab
        };

        if ui.is_rect_visible(rect) {
            let painter = ui.painter_at(rect);
            let scale = (rect.height() / 39.0).min(rect.width() / 23.0);
            let center = rect.center() - vec2(0.0, scale * 0.7);
            let floor = center + vec2(0.0, scale * 16.5);
            paint_stage(&painter, rect, center, floor, scale);
            let camera = Camera::new(self.yaw, self.pitch, center, scale);
            paint_model(&painter, camera, valid_skin(skin), cape, slim);
            painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
        }

        response.on_hover_cursor(cursor)
    }
}

pub fn paint_skin_thumbnail(painter: &Painter, rect: Rect, skin: &RgbaImage, slim: bool) {
    if !rect.is_positive() || !painter.clip_rect().intersects(rect) {
        return;
    }

    let scale = (rect.height() / 36.0).min(rect.width() / 21.0);
    let camera = Camera::new(DEFAULT_YAW, DEFAULT_PITCH, rect.center(), scale);
    paint_model(
        &painter.with_clip_rect(rect),
        camera,
        valid_skin(Some(skin)),
        None,
        slim,
    );
}

pub fn paint_head(painter: &Painter, rect: Rect, skin: Option<&RgbaImage>) {
    let size = rect.width().min(rect.height());
    let square = Rect::from_center_size(rect.center(), Vec2::splat(size));
    let skin = valid_skin(skin);
    let base = body_texture(skin, Part::Head);
    let face = Atlas::new(0, 0, [8, 8, 8]).face(Side::Front);
    let hat = Atlas::new(32, 0, [8, 8, 8]).face(Side::Front);
    let show_hat = skin.is_some_and(show_head_overlay);
    let step = size / 8.0;

    for y in 0..8 {
        for x in 0..8 {
            let pixel = Rect::from_min_size(
                square.min + vec2(x as f32 * step, y as f32 * step),
                Vec2::splat(step),
            );
            let color = base.pixel(face, Side::Front, x, y);
            painter.rect_filled(pixel, 0.0, pixel_color(color, 1.0));
            if let Some(image) = skin.filter(|_| show_hat) {
                let (column, row) = hat.pixel(x, y);
                let color = image.get_pixel(column, row).0;
                painter.rect_filled(pixel, 0.0, pixel_color(color, 1.0));
            }
        }
    }
}

pub fn paint_cape(painter: &Painter, rect: Rect, cape: Option<&RgbaImage>) {
    let side = Side::Back;
    let pixels = cape_face(side);
    let size = vec2(pixels.width as f32, pixels.height as f32);
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let display_rect = Rect::from_center_size(rect.center(), size * scale);

    let Some(texture) = cape.and_then(Texture::cape) else {
        painter.rect_filled(display_rect, 2.0, STAGE);
        painter.rect_stroke(
            display_rect,
            2.0,
            Stroke::new(1.0_f32, BORDER),
            StrokeKind::Inside,
        );
        return;
    };

    let mut mesh = Mesh::default();
    paint_face(
        &mut mesh,
        ModelFace {
            side,
            pixels,
            texture,
            corners: [
                display_rect.left_top(),
                display_rect.right_top(),
                display_rect.left_bottom(),
            ],
            depth: 0.0,
            light: 1.0,
        },
    );
    painter.add(Shape::mesh(mesh));
}

fn paint_stage(painter: &Painter, rect: Rect, center: Pos2, floor: Pos2, scale: f32) {
    painter.rect_filled(rect, 12.0, STAGE);

    let mut glow = Mesh::default();
    let radius = vec2(rect.width() * 0.46, rect.height() * 0.48);
    glow.colored_vertex(center, Color32::from_rgb(36, 51, 51));
    for segment in 0..48 {
        let angle = segment as f32 / 48.0 * TAU;
        let offset = vec2(angle.cos() * radius.x, angle.sin() * radius.y);
        glow.colored_vertex(center + offset, STAGE);
        glow.add_triangle(0, segment + 1, (segment + 1) % 48 + 1);
    }
    painter.add(Shape::mesh(glow));

    let grid_width = (rect.width() * 0.43).min(scale * 19.0);
    let grid_height = (floor.y - center.y) * 0.58;
    let grid_origin = floor - vec2(0.0, grid_height * 0.64);
    let grid_end = (floor.y + scale * 2.0).min(rect.bottom() - 6.0);
    let grid_color = Color32::from_rgba_unmultiplied(121, 171, 151, 26);
    for line in -4..=4 {
        let offset = line as f32 * grid_width / 4.0;
        let from = grid_origin + vec2(offset * 0.45, 0.0);
        let to = pos2(floor.x + offset, grid_end);
        painter.line_segment([from, to], Stroke::new(1.0_f32, grid_color));
    }
    for ratio in [0.0, 0.14, 0.32, 0.54, 0.76, 1.0] {
        let y = egui::lerp(grid_origin.y..=grid_end, ratio);
        let half = grid_width * egui::lerp(0.45..=1.0, ratio);
        painter.line_segment(
            [pos2(floor.x - half, y), pos2(floor.x + half, y)],
            Stroke::new(1.0_f32, grid_color),
        );
    }

    for layer in 0..5 {
        let spread = 1.0 - layer as f32 * 0.10;
        let size = vec2(scale * 7.6 * spread, scale * 1.95 * spread);
        let tint = Color32::from_rgba_unmultiplied(10, 14, 15, 28);
        painter.add(Shape::ellipse_filled(floor, size, tint));
    }
}

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    z: f32,
}

impl Point {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

struct Camera {
    yaw_sin: f32,
    yaw_cos: f32,
    pitch_sin: f32,
    pitch_cos: f32,
    center: Pos2,
    scale: f32,
}

impl Camera {
    fn new(yaw: f32, pitch: f32, center: Pos2, scale: f32) -> Self {
        let (yaw_sin, yaw_cos) = yaw.sin_cos();
        let (pitch_sin, pitch_cos) = pitch.sin_cos();
        Self {
            yaw_sin,
            yaw_cos,
            pitch_sin,
            pitch_cos,
            center,
            scale,
        }
    }

    fn rotate(&self, point: Point) -> Point {
        let x = point.x * self.yaw_cos + point.z * self.yaw_sin;
        let z = point.z * self.yaw_cos - point.x * self.yaw_sin;
        Point::new(
            x,
            point.y * self.pitch_cos - z * self.pitch_sin,
            point.y * self.pitch_sin + z * self.pitch_cos,
        )
    }

    fn position(&self, point: Point) -> Pos2 {
        self.center + vec2(point.x, -point.y) * self.scale
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Side {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    const ALL: [Self; 6] = [
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
    ];

    fn normal(self) -> Point {
        match self {
            Self::Front => Point::new(0.0, 0.0, 1.0),
            Self::Back => Point::new(0.0, 0.0, -1.0),
            Self::Left => Point::new(-1.0, 0.0, 0.0),
            Self::Right => Point::new(1.0, 0.0, 0.0),
            Self::Top => Point::new(0.0, 1.0, 0.0),
            Self::Bottom => Point::new(0.0, -1.0, 0.0),
        }
    }

    fn corners(self, low: Point, high: Point) -> [Point; 3] {
        let Point {
            x: left,
            y: bottom,
            z: back,
        } = low;
        let Point {
            x: right,
            y: top,
            z: front,
        } = high;
        let (start, right, down) = match self {
            Self::Front => (
                (left, top, front),
                (right, top, front),
                (left, bottom, front),
            ),
            Self::Back => ((right, top, back), (left, top, back), (right, bottom, back)),
            Self::Left => ((left, top, back), (left, top, front), (left, bottom, back)),
            Self::Right => (
                (right, top, front),
                (right, top, back),
                (right, bottom, front),
            ),
            Self::Top => ((left, top, front), (right, top, front), (left, top, back)),
            Self::Bottom => (
                (left, bottom, front),
                (right, bottom, front),
                (left, bottom, back),
            ),
        };
        [start, right, down].map(|(x, y, z)| Point::new(x, y, z))
    }
}

#[derive(Clone, Copy)]
struct Atlas {
    u: u32,
    v: u32,
    size: [u32; 3],
    mirrored: bool,
}

impl Atlas {
    fn new(u: u32, v: u32, size: [u32; 3]) -> Self {
        Self {
            u,
            v,
            size,
            mirrored: false,
        }
    }

    fn mirrored(self) -> Self {
        Self {
            mirrored: true,
            ..self
        }
    }

    fn face(self, side: Side) -> FacePixels {
        let [width, height, depth] = self.size;
        let side = match (side, self.mirrored) {
            (Side::Left, true) => Side::Right,
            (Side::Right, true) => Side::Left,
            (unchanged, _) => unchanged,
        };
        let (x, y, width, height) = match side {
            Side::Front => (depth, depth, width, height),
            Side::Back => (2 * depth + width, depth, width, height),
            Side::Left => (0, depth, depth, height),
            Side::Right => (depth + width, depth, depth, height),
            Side::Top => (depth, 0, width, depth),
            Side::Bottom => (depth + width, 0, width, depth),
        };
        FacePixels {
            x: self.u + x,
            y: self.v + y,
            width,
            height,
            mirrored: self.mirrored,
        }
    }
}

#[derive(Clone, Copy)]
struct FacePixels {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    mirrored: bool,
}

impl FacePixels {
    fn pixel(self, x: u32, y: u32) -> (u32, u32) {
        let offset = if self.mirrored { self.width - 1 - x } else { x };
        (self.x + offset, self.y + y)
    }
}

fn cape_face(side: Side) -> FacePixels {
    // The worn cape is turned 180° around Y relative to its local texture layout.
    let atlas_side = match side {
        Side::Front => Side::Back,
        Side::Back => Side::Front,
        Side::Left => Side::Right,
        Side::Right => Side::Left,
        Side::Top | Side::Bottom => side,
    };
    FacePixels {
        mirrored: matches!(side, Side::Top | Side::Bottom),
        ..Atlas::new(0, 0, CAPE_SIZE).face(atlas_side)
    }
}

#[derive(Clone, Copy)]
enum Part {
    Head,
    Torso,
    Arm,
    Leg,
}

#[derive(Clone, Copy)]
enum Texture<'a> {
    Skin(&'a RgbaImage, bool),
    Cape(&'a RgbaImage, u32),
    Default(Part),
}

impl Texture<'_> {
    fn cape(image: &RgbaImage) -> Option<Texture<'_>> {
        let scale = (image.width() / 64).max(1);
        (image.width() >= 22 * scale && image.height() >= 17 * scale)
            .then_some(Texture::Cape(image, scale))
    }

    fn pixel(self, face: FacePixels, side: Side, x: u32, y: u32) -> [u8; 4] {
        let (u, v) = face.pixel(x, y);
        match self {
            Self::Skin(image, opaque) => {
                let mut pixel = image.get_pixel(u, v).0;
                if opaque {
                    pixel[3] = 255;
                }
                pixel
            }
            Self::Cape(image, scale) => {
                image
                    .get_pixel(u * scale + scale / 2, v * scale + scale / 2)
                    .0
            }
            Self::Default(part) => default_pixel(part, side, x, y),
        }
    }
}

fn valid_skin(skin: Option<&RgbaImage>) -> Option<&RgbaImage> {
    skin.filter(|image| matches!(image.dimensions(), (64, 64) | (64, 32)))
}

fn body_texture(skin: Option<&RgbaImage>, part: Part) -> Texture<'_> {
    skin.map_or(Texture::Default(part), |image| Texture::Skin(image, true))
}

fn show_head_overlay(skin: &RgbaImage) -> bool {
    skin.height() == 64 || (0..32).any(|y| (32..64).any(|x| skin.get_pixel(x, y).0[3] < 128))
}

struct ModelFace<'a> {
    side: Side,
    pixels: FacePixels,
    texture: Texture<'a>,
    corners: [Pos2; 3],
    depth: f32,
    light: f32,
}

struct Model<'a> {
    faces: Vec<ModelFace<'a>>,
    camera: Camera,
    skin: Option<&'a RgbaImage>,
}

impl<'a> Model<'a> {
    fn part(&mut self, part: Part, bounds: [Point; 2], base: Atlas, outer: Atlas) {
        self.cuboid(bounds, base, body_texture(self.skin, part), false);
        if let Some(skin) = self.skin {
            let head = matches!(part, Part::Head);
            if (head && show_head_overlay(skin)) || (!head && skin.height() == 64) {
                let [low, high] = bounds;
                let offset = if head { 0.5 } else { 0.25 };
                let low = Point::new(low.x - offset, low.y - offset, low.z - offset);
                let high = Point::new(high.x + offset, high.y + offset, high.z + offset);
                self.cuboid([low, high], outer, Texture::Skin(skin, false), false);
            }
        }
    }

    fn cuboid(&mut self, bounds: [Point; 2], atlas: Atlas, texture: Texture<'a>, cape: bool) {
        let [low, high] = bounds;
        for side in Side::ALL {
            let mut normal = side.normal();
            if cape {
                normal = tilt_cape(normal, 0.0, 0.0);
            }
            let direction = self.camera.rotate(normal);
            if direction.z <= 0.001 {
                continue;
            }

            let camera_points = side.corners(low, high).map(|point| {
                let point = if cape {
                    tilt_cape(point, 24.0, -2.4)
                } else {
                    point
                };
                self.camera
                    .rotate(Point::new(point.x, point.y - 16.0, point.z))
            });
            let [start, right, down] = camera_points;
            let depth = (right.z + down.z) * 0.5;
            let light = 0.80 + 0.19 * normal.y + 0.10 * direction.z - 0.07 * direction.x;
            self.faces.push(ModelFace {
                side,
                pixels: if cape {
                    cape_face(side)
                } else {
                    atlas.face(side)
                },
                texture,
                corners: [start, right, down].map(|point| self.camera.position(point)),
                depth,
                light: light.clamp(0.54, 1.0),
            });
        }
    }
}

fn tilt_cape(point: Point, y: f32, z: f32) -> Point {
    let (sin, cos) = 0.19_f32.sin_cos();
    Point::new(
        point.x,
        y + (point.y - y) * cos - (point.z - z) * sin,
        z + (point.y - y) * sin + (point.z - z) * cos,
    )
}

fn paint_model(
    painter: &Painter,
    camera: Camera,
    skin: Option<&RgbaImage>,
    cape: Option<&RgbaImage>,
    slim: bool,
) {
    let mut model = Model {
        faces: Vec::with_capacity(40),
        camera,
        skin,
    };
    let legacy = skin.is_some_and(|image| image.height() == 32);

    model.part(
        Part::Head,
        [Point::new(-4.0, 24.0, -4.0), Point::new(4.0, 32.0, 4.0)],
        Atlas::new(0, 0, [8, 8, 8]),
        Atlas::new(32, 0, [8, 8, 8]),
    );
    model.part(
        Part::Torso,
        [Point::new(-4.0, 12.0, -2.0), Point::new(4.0, 24.0, 2.0)],
        Atlas::new(16, 16, [8, 12, 4]),
        Atlas::new(16, 32, [8, 12, 4]),
    );

    let arm_width = if slim { 3 } else { 4 };
    let arm_pixels = [if legacy { 4 } else { arm_width }, 12, 4];
    let edge = 4.2 + arm_width as f32;
    let arm_top = if slim { 23.5 } else { 24.0 };
    let arm_bottom = arm_top - 12.0;
    let right_arm = Atlas::new(40, 16, arm_pixels);
    let left_arm = if legacy {
        right_arm.mirrored()
    } else {
        Atlas::new(32, 48, arm_pixels)
    };

    model.part(
        Part::Arm,
        [
            Point::new(-edge, arm_bottom, -2.0),
            Point::new(-4.2, arm_top, 2.0),
        ],
        right_arm,
        Atlas::new(40, 32, arm_pixels),
    );
    model.part(
        Part::Arm,
        [
            Point::new(4.2, arm_bottom, -2.0),
            Point::new(edge, arm_top, 2.0),
        ],
        left_arm,
        Atlas::new(48, 48, arm_pixels),
    );

    let right_leg = Atlas::new(0, 16, [4, 12, 4]);
    let left_leg = if legacy {
        right_leg.mirrored()
    } else {
        Atlas::new(16, 48, [4, 12, 4])
    };
    model.part(
        Part::Leg,
        [Point::new(-4.15, 0.0, -2.0), Point::new(-0.15, 12.0, 2.0)],
        right_leg,
        Atlas::new(0, 32, [4, 12, 4]),
    );
    model.part(
        Part::Leg,
        [Point::new(0.15, 0.0, -2.0), Point::new(4.15, 12.0, 2.0)],
        left_leg,
        Atlas::new(0, 48, [4, 12, 4]),
    );

    if let Some(cape) = cape.and_then(Texture::cape) {
        model.cuboid(
            [Point::new(-5.0, 8.0, -3.4), Point::new(5.0, 24.0, -2.4)],
            Atlas::new(0, 0, CAPE_SIZE),
            cape,
            true,
        );
    }

    model
        .faces
        .sort_by(|left, right| left.depth.total_cmp(&right.depth));
    let mut mesh = Mesh::default();
    for face in model.faces {
        paint_face(&mut mesh, face);
    }
    painter.add(Shape::mesh(mesh));
}

fn paint_face(mesh: &mut Mesh, face: ModelFace<'_>) {
    let [origin, right, down] = face.corners;
    let u = (right - origin) / face.pixels.width as f32;
    let v = (down - origin) / face.pixels.height as f32;
    for y in 0..face.pixels.height {
        for x in 0..face.pixels.width {
            let pixel = face.texture.pixel(face.pixels, face.side, x, y);
            if pixel[3] == 0 {
                continue;
            }
            let point = origin + u * x as f32 + v * y as f32;
            let color = pixel_color(pixel, face.light);
            let index = mesh.vertices.len() as u32;
            for vertex in [point, point + u, point + v, point + u + v] {
                mesh.colored_vertex(vertex, color);
            }
            mesh.add_triangle(index, index + 1, index + 2);
            mesh.add_triangle(index + 1, index + 2, index + 3);
        }
    }
}

fn pixel_color([r, g, b, a]: [u8; 4], light: f32) -> Color32 {
    let shade = |channel| (f32::from(channel) * light).round() as u8;
    Color32::from_rgba_unmultiplied(shade(r), shade(g), shade(b), a)
}

fn default_pixel(part: Part, side: Side, x: u32, y: u32) -> [u8; 4] {
    let variation = (x * 7 + y * 11 + (x + 1) * y * 3) % 11;
    let front = matches!(side, Side::Front);
    let [r, g, b]: [u8; 3] = match part {
        Part::Head if matches!(side, Side::Top | Side::Back) || y < 2 => [46, 57, 49],
        Part::Head if front && y == 3 && (1..=6).contains(&x) => [64, 78, 67],
        Part::Head if front && y == 4 && matches!(x, 1 | 2 | 5 | 6) => [155, 208, 175],
        Part::Head if front && y == 4 && matches!(x, 3 | 4) => [56, 76, 67],
        Part::Head if front && y == 6 && matches!(x, 3 | 4) => [130, 78, 56],
        Part::Head if !front && (y < 4 || x >= 6) => [54, 66, 55],
        Part::Head => [188, 133, 98],
        Part::Torso if front && y == 2 && x >= 5 => [174, 215, 167],
        Part::Torso if front && y <= 3 && matches!(x, 3 | 4) => [53, 65, 62],
        Part::Torso if front && x == 4 => [105, 141, 116],
        Part::Torso if y >= 10 => [39, 67, 62],
        Part::Torso if front && y == 8 && matches!(x, 1 | 2 | 5 | 6) => [53, 99, 83],
        Part::Torso => [66, 126, 103],
        Part::Arm if y >= 10 => [174, 118, 84],
        Part::Arm if y >= 8 => [44, 73, 67],
        Part::Arm if y == 2 => [118, 172, 139],
        Part::Arm => [66, 126, 104],
        Part::Leg if y == 10 => [97, 110, 95],
        Part::Leg if y == 11 => [63, 77, 68],
        Part::Leg if y >= 8 => [36, 48, 46],
        Part::Leg if front && y == 4 => [82, 99, 88],
        Part::Leg if x == 0 => [49, 67, 58],
        Part::Leg => [61, 80, 70],
    };
    [
        r + variation as u8,
        g + variation as u8,
        b + variation as u8,
        255,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_limbs_reverse_each_face_and_exchange_the_sides() {
        let atlas = Atlas::new(40, 16, [4, 12, 4]).mirrored();
        let front = atlas.face(Side::Front);
        let outer = atlas.face(Side::Left);

        assert_eq!(front.pixel(0, 0), (47, 20));
        assert_eq!(front.pixel(3, 11), (44, 31));
        assert_eq!(outer.pixel(0, 0), (51, 20));
    }

    #[test]
    fn using_the_slim_model_reads_three_pixel_front_and_back_arm_faces() {
        let atlas = Atlas::new(40, 16, [3, 12, 4]);

        assert_eq!(atlas.face(Side::Front).width, 3);
        assert_eq!(atlas.face(Side::Back).pixel(0, 0), (51, 20));
        assert_eq!(atlas.face(Side::Right).width, 4);
    }

    #[test]
    fn cape_tile_reads_the_outer_face_in_screen_order_from_a_scaled_texture() {
        let mut cape = RgbaImage::new(128, 64);
        cape.put_pixel(3, 3, image::Rgba([36, 97, 83, 255]));
        cape.put_pixel(21, 3, image::Rgba([165, 74, 46, 255]));
        cape.put_pixel(25, 3, image::Rgba([83, 83, 83, 255]));
        let output = egui::Context::default().run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(10.0, 16.0));
            paint_cape(&painter, rect, Some(&cape));
        });
        let texture = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .unwrap();

        assert_eq!(texture.vertices[0].color, Color32::from_rgb(36, 97, 83));
        assert_eq!(texture.vertices[4].color, Color32::from_rgb(165, 74, 46));
    }

    #[test]
    fn worn_cape_applies_the_180_degree_y_rotation_to_all_texture_faces() {
        let image = RgbaImage::new(64, 64);
        let cape = Texture::cape(&image).unwrap();
        let directions = [
            (0.0, 0.0, Side::Front, (12, 1), (21, 16)),
            (PI, 0.0, Side::Back, (1, 1), (10, 16)),
            (PI / 2.0, 0.0, Side::Left, (11, 1), (11, 16)),
            (-PI / 2.0, 0.0, Side::Right, (0, 1), (0, 16)),
            (0.0, PI / 2.0, Side::Top, (10, 0), (1, 0)),
            (0.0, -PI / 2.0, Side::Bottom, (20, 0), (11, 0)),
        ];
        for (yaw, pitch, side, top_left, bottom_right) in directions {
            let mut model = Model {
                faces: Vec::new(),
                camera: Camera::new(yaw, pitch, Pos2::ZERO, 1.0),
                skin: None,
            };
            model.cuboid(
                [Point::new(-5.0, 8.0, -3.4), Point::new(5.0, 24.0, -2.4)],
                Atlas::new(0, 0, CAPE_SIZE),
                cape,
                true,
            );
            let pixels = model
                .faces
                .into_iter()
                .find(|face| face.side == side)
                .unwrap()
                .pixels;

            assert_eq!(pixels.pixel(0, 0), top_left, "{side:?} top-left");
            assert_eq!(
                pixels.pixel(pixels.width - 1, pixels.height - 1),
                bottom_right,
                "{side:?} bottom-right",
            );
        }
    }
}
