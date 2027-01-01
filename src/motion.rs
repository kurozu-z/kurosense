use eframe::egui::*;
#[path = "model_render.rs"]
mod model_render;
pub use model_render::Cache as ModelCache;
pub struct Pose(pub [f32; 4]);
impl Default for Pose {
    fn default() -> Self {
        Self([1., 0., 0., 0.])
    }
}
impl Pose {
    pub fn step(&mut self, raw: [i16; 3], dt: f32) {
        if dt > 0.09 {
            return;
        }
        let [a, b, c] = raw.map(|r| {
            if r.unsigned_abs() < 23 {
                0.
            } else {
                (r as f32 / 16.4).to_radians() * dt * 0.5
            }
        });
        let [w, x, y, z] = self.0;
        let p = [
            w - x * a - y * b - z * c,
            x + w * a + y * c - z * b,
            y + w * b + z * a - x * c,
            z + w * c + x * b - y * a,
        ];
        let n = p.iter().map(|f| f * f).sum::<f32>().sqrt();
        self.0 = p.map(|f| f / n);
    }
    fn rotate(&self, [a, b, c]: [f32; 3]) -> [f32; 3] {
        let [w, x, y, z] = self.0;
        let (i, j, k) = (
            2. * (y * c - z * b),
            2. * (z * a - x * c),
            2. * (x * b - y * a),
        );
        [
            a + w * i + y * k - z * j,
            b + w * j + z * i - x * k,
            c + w * k + x * j - y * i,
        ]
    }
    pub fn draw(&self,p:&Painter,center:Pos2,zoom:f32,cache:&mut ModelCache){cache.draw(p,center,zoom,self)}
}
#[test]
fn quarter_turn() {
    let mut q = Pose::default();
    for _ in 0..1000 {
        q.step([0, 1476, 0], 0.001)
    }
    assert!((q.rotate([1., 0., 0.])[2] + 1.).abs() < 0.001);
}
