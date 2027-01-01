use super::Pose;
use eframe::{
    egui::*,
    egui_glow::CallbackFn,
    glow::{self as gl, HasContext},
};
use std::sync::{Arc, Mutex};
const VERT: &[u8] = include_bytes!("../assets/dualsense/vertices.bin");
const IND: &[u8] = include_bytes!("../assets/dualsense/indices.bin");
const GROUPS: [(i32, i32); 3] = [(138180, 0), (154992, 552720), (41856, 1172688)];
const MAPS: [&[u8]; 10] = [
    include_bytes!("../assets/dualsense/0-base.png"),
    include_bytes!("../assets/dualsense/0-normal.png"),
    include_bytes!("../assets/dualsense/0-mr.png"),
    include_bytes!("../assets/dualsense/0-emit.png"),
    include_bytes!("../assets/dualsense/1-base.png"),
    include_bytes!("../assets/dualsense/1-normal.png"),
    include_bytes!("../assets/dualsense/1-mr.png"),
    include_bytes!("../assets/dualsense/2-base.png"),
    include_bytes!("../assets/dualsense/2-normal.png"),
    include_bytes!("../assets/dualsense/2-mr.png"),
];
const VS: &str = r#"#version 140
in vec3 pos; in vec3 normal; in vec4 tangent; in vec2 uv;
uniform vec4 quat;
out vec3 N; out vec3 T; out float W; out vec2 UV;out vec3 P;
vec3 orient(vec3 a){
 vec3 v=a+2.0*cross(quat.yzw,cross(quat.yzw,a)+quat.x*a);
 return vec3(v.x,0.77*v.y-0.638*v.z,0.638*v.y+0.77*v.z);
}
void main(){
 P=orient(pos);N=orient(normal);T=orient(tangent.xyz);W=tangent.w;UV=uv;
 gl_Position=vec4(P.x*.90,P.y*.90,-P.z*.62,1.);
}"#;
const FS: &str = r#"#version 140
in vec3 N;in vec3 T;in float W;in vec2 UV;in vec3 P;
uniform sampler2D baseMap;uniform sampler2D normalMap;uniform sampler2D materialMap;
uniform sampler2D emitMap;uniform int mode;uniform int alphaBlend;uniform int emissive;
out vec4 frag;
void main(){
 vec4 base=texture(baseMap,UV);
 float alpha=alphaBlend==0?1.:base.a;
 if((mode==0 && alpha<0.98)||(mode==1&&(alpha<0.025||alpha>=0.98)))discard;
 vec3 n=normalize(N);vec3 t=normalize(T-n*dot(T,n));vec3 b=cross(n,t)*sign(W);
 vec3 detail=texture(normalMap,UV).xyz*2.-1.;
 n=normalize(mat3(t,b,n)*detail);
 vec3 l=normalize(vec3(-0.48,0.74,0.69));
 vec3 h=normalize(l+vec3(0.,0.,1.));
 vec2 mr=texture(materialMap,UV).gb;
 float diff=max(0.,dot(n,l));
 float gloss=pow(max(dot(n,h),0.),mix(120.,8.,mr.x))*mix(.12,.035,mr.x);
 float reflectance=pow(1.-clamp(n.z,0.,1.),3.);
 vec3 c=base.rgb*(.68+.075*n.y+.28*diff)+vec3(gloss)+vec3(.035,.045,.058)*reflectance;
 if(emissive!=0)c+=texture(emitMap,UV).rgb*.75;
 frag=vec4(min(c,vec3(1.)),alpha);
}"#;
// eframe keeps this GL context current on its paint thread; buffers and textures are allocated
// once for the viewport. A change of pose sends a quaternion, not a new CPU-rendered image.
struct Gpu {
    program: gl::NativeProgram,
    vao: Option<gl::NativeVertexArray>,
    buffers: Vec<gl::NativeBuffer>,
    textures: Vec<gl::NativeTexture>,
    q: Option<gl::NativeUniformLocation>,
    mode: Option<gl::NativeUniformLocation>,
    alpha: Option<gl::NativeUniformLocation>,
    emit: Option<gl::NativeUniformLocation>,
}
impl Gpu {
    unsafe fn create(g: &gl::Context) -> Result<Self, String> {
        let program = g.create_program()?;
        let mut gpu = Self {
            program,
            vao: None,
            buffers: vec![],
            textures: vec![],
            q: None,
            mode: None,
            alpha: None,
            emit: None,
        };
        match gpu.init(g) {
            Ok(()) => Ok(gpu),
            Err(e) => {
                gpu.destroy(g);
                Err(e)
            }
        }
    }
    unsafe fn init(&mut self, g: &gl::Context) -> Result<(), String> {
        for (kind, src) in [(gl::VERTEX_SHADER, VS), (gl::FRAGMENT_SHADER, FS)] {
            let s = g.create_shader(kind)?;
            g.shader_source(s, src);
            g.compile_shader(s);
            if !g.get_shader_compile_status(s) {
                let msg = g.get_shader_info_log(s);
                g.delete_shader(s);
                return Err(msg);
            }
            g.attach_shader(self.program, s);
            g.delete_shader(s);
        }
        for (i, n) in ["pos", "normal", "tangent", "uv"].into_iter().enumerate() {
            g.bind_attrib_location(self.program, i as u32, n)
        }
        g.link_program(self.program);
        if !g.get_program_link_status(self.program) {
            return Err(g.get_program_info_log(self.program));
        }
        g.use_program(Some(self.program));
        let loc = |k| g.get_uniform_location(self.program, k);
        self.q = loc("quat");
        self.mode = loc("mode");
        self.emit = loc("emissive");
        self.alpha = loc("alphaBlend");
        for (i, s) in ["baseMap", "normalMap", "materialMap", "emitMap"]
            .into_iter()
            .enumerate()
        {
            g.uniform_1_i32(loc(s).as_ref(), i as i32)
        }
        self.vao = Some(g.create_vertex_array()?);
        g.bind_vertex_array(self.vao);
        for (k, data) in [(gl::ARRAY_BUFFER, VERT), (gl::ELEMENT_ARRAY_BUFFER, IND)] {
            let b = g.create_buffer()?;
            self.buffers.push(b);
            g.bind_buffer(k, Some(b));
            g.buffer_data_u8_slice(k, data, gl::STATIC_DRAW);
        }
        for (i, (size, offset)) in [(3, 0), (3, 12), (4, 24), (2, 40)].into_iter().enumerate() {
            g.enable_vertex_attrib_array(i as u32);
            g.vertex_attrib_pointer_f32(i as u32, size, gl::FLOAT, false, 48, offset);
        }
        g.active_texture(gl::TEXTURE0);
        g.pixel_store_i32(gl::UNPACK_ALIGNMENT, 4);
        for src in MAPS {
            let image = image::load_from_memory_with_format(src, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?
                .into_rgba8();
            let tx = g.create_texture()?;
            self.textures.push(tx);
            g.bind_texture(gl::TEXTURE_2D, Some(tx));
            g.tex_image_2d(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as i32,
                image.width() as i32,
                image.height() as i32,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                gl::PixelUnpackData::Slice(Some(image.as_raw())),
            );
            g.tex_parameter_i32(
                gl::TEXTURE_2D,
                gl::TEXTURE_MIN_FILTER,
                gl::LINEAR_MIPMAP_LINEAR as i32,
            );
            g.tex_parameter_i32(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
            g.generate_mipmap(gl::TEXTURE_2D);
        }
        Ok(())
    }
    unsafe fn paint(&self, g: &gl::Context, q: [f32; 4]) {
        g.enable(gl::DEPTH_TEST);
        g.depth_func(gl::LEQUAL);
        g.depth_mask(true);
        g.clear_depth_f32(1.);
        g.clear(gl::DEPTH_BUFFER_BIT);
        g.disable(gl::CULL_FACE);
        g.disable(gl::BLEND);
        g.use_program(Some(self.program));
        g.bind_vertex_array(self.vao);
        g.uniform_4_f32(self.q.as_ref(), q[0], q[1], q[2], q[3]);
        for pass in 0..2 {
            if pass == 1 {
                g.enable(gl::BLEND);
                g.blend_func_separate(
                    gl::SRC_ALPHA,
                    gl::ONE_MINUS_SRC_ALPHA,
                    gl::ONE,
                    gl::ONE_MINUS_SRC_ALPHA,
                );
                g.depth_mask(false);
            }
            g.uniform_1_i32(self.mode.as_ref(), pass);
            for (i, (count, off)) in GROUPS.into_iter().enumerate() {
                if pass == 1 && i == 2 {
                    continue;
                }
                let ids = [[0, 1, 2, 3], [4, 5, 6, 3], [7, 8, 9, 3]][i];
                for (unit, idx) in ids.into_iter().enumerate() {
                    g.active_texture(gl::TEXTURE0 + unit as u32);
                    g.bind_texture(gl::TEXTURE_2D, Some(self.textures[idx]));
                }
                g.uniform_1_i32(self.emit.as_ref(), (i == 0) as i32);
                g.uniform_1_i32(self.alpha.as_ref(), (i != 2) as i32);
                g.draw_elements(gl::TRIANGLES, count, gl::UNSIGNED_INT, off);
            }
        }
        for unit in (0..4).rev() {
            g.active_texture(gl::TEXTURE0 + unit);
            g.bind_texture(gl::TEXTURE_2D, None)
        }
        g.depth_mask(true);
        g.disable(gl::DEPTH_TEST);
        g.bind_vertex_array(None);
    }
    unsafe fn destroy(&mut self, g: &gl::Context) {
        for t in self.textures.drain(..) {
            g.delete_texture(t);
        }
        for b in self.buffers.drain(..) {
            g.delete_buffer(b);
        }
        if let Some(v) = self.vao.take() {
            g.delete_vertex_array(v);
        }
        g.delete_program(self.program);
    }
}
#[derive(Default)]
enum Backend {
    #[default]
    Cold,
    Ready(Gpu),
    Error(String),
}
#[derive(Default)]
pub struct Cache {
    gpu: Arc<Mutex<Backend>>,
}
impl Cache {
    pub fn draw(&mut self, p: &Painter, center: Pos2, zoom: f32, pose: &Pose) {
        let state = self.gpu.clone();
        let q = pose.0;
        let rect = Rect::from_center_size(center, vec2(464., 464.) * zoom);
        if let Ok(r) = state.lock() {
            if let Backend::Error(msg) = &*r {
                p.text(
                    center,
                    Align2::CENTER_CENTER,
                    format!("3D renderer: {msg}"),
                    FontId::proportional(12.),
                    Color32::LIGHT_RED,
                );
                return;
            }
        }
        p.add(PaintCallback {
            rect,
            callback: Arc::new(CallbackFn::new(move |_info, painter| {
                if let Ok(mut r) = state.lock() {
                    unsafe {
                        let g = painter.gl();
                        if matches!(&*r, Backend::Cold) {
                            *r = match Gpu::create(g) {
                                Ok(gpu) => Backend::Ready(gpu),
                                Err(e) => Backend::Error(e),
                            }
                        }
                        if let Backend::Ready(gpu) = &*r {
                            gpu.paint(g, q)
                        }
                    }
                }
            })),
        });
    }
    pub fn close(&mut self, g: &gl::Context) {
        if let Ok(mut r) = self.gpu.lock() {
            if let Backend::Ready(x) = &mut *r {
                unsafe { x.destroy(g) }
            }
            *r = Backend::Cold;
        }
    }
}
#[test]
fn full_mesh_indices_and_materials() {
    assert_eq!(VERT.len(), 61_391 * 48);
    assert_eq!(IND.len() / 12, 111_676);
    for b in IND.chunks_exact(4) {
        assert!((u32::from_le_bytes(b.try_into().unwrap()) as usize) < VERT.len() / 48);
    }
    let mut offset = 0;
    for (count, off) in GROUPS {
        assert_eq!(off, offset);
        offset += count * 4;
    }
    assert_eq!(offset as usize, IND.len());
    for b in MAPS {
        assert_eq!(&b[0..8], b"\x89PNG\r\n\x1a\n");
    }
}
