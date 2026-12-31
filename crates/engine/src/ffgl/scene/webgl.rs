//! The OpenGL calls a scene's WebGL2 context (`host.js`) is made of, as functions V8 can call.
//!
//! The scene is somebody else's code, so nothing here trusts a size it gives: a picture smaller than
//! the size it is said to have is refused before OpenGL reads past its end, and no call writes into
//! the scene's memory (`readPixels` and `getBufferSubData` are left out).
use std::ffi::{CString, c_char, c_void};
use std::sync::atomic::{AtomicU32, Ordering};

type Scope<'s, 'i> = v8::PinScope<'s, 'i>;
type Args<'s> = v8::FunctionCallbackArguments<'s>;
type Ret<'s> = v8::ReturnValue<'s, v8::Value>;

/// The canvas' samples a pixel, as browsers' antialiased canvases have.
const SAMPLES: i32 = 4;

const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_READ_FRAMEBUFFER: u32 = 0x8CA8;
const GL_DRAW_FRAMEBUFFER: u32 = 0x8CA9;
const GL_RENDERBUFFER: u32 = 0x8D41;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_DEPTH_STENCIL_ATTACHMENT: u32 = 0x821A;
const GL_RGBA8: u32 = 0x8058;
const GL_DEPTH24_STENCIL8: u32 = 0x88F0;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_NEAREST: u32 = 0x2600;
const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_FRAMEBUFFER_SRGB: u32 = 0x8DB9;
const GL_PROGRAM_POINT_SIZE: u32 = 0x8642;
const GL_TEXTURE_CUBE_MAP_SEAMLESS: u32 = 0x884F;
const GL_INFO_LOG_LENGTH: u32 = 0x8B84;

use super::super::gl::gl_functions;

gl_functions! {
    fn glGetError() -> u32;
    fn glGetIntegerv(name: u32, into: *mut i32);
    fn glActiveTexture(unit: u32);
    fn glBlendColor(r: f32, g: f32, b: f32, a: f32);
    fn glBlendEquation(mode: u32);
    fn glBlendEquationSeparate(rgb: u32, alpha: u32);
    fn glBlendFunc(from: u32, to: u32);
    fn glBlendFuncSeparate(from: u32, to: u32, from_alpha: u32, to_alpha: u32);
    #[allow(clippy::too_many_arguments)]
    fn glBlitFramebuffer(x0: i32, y0: i32, x1: i32, y1: i32, to_x0: i32, to_y0: i32, to_x1: i32, to_y1: i32, mask: u32, filter: u32);
    fn glCheckFramebufferStatus(target: u32) -> u32;
    fn glClear(mask: u32);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClearDepth(depth: f64);
    fn glClearStencil(value: i32);
    fn glClearBufferiv(buffer: u32, index: i32, value: *const i32);
    fn glClearBufferuiv(buffer: u32, index: i32, value: *const u32);
    fn glClearBufferfv(buffer: u32, index: i32, value: *const f32);
    fn glColorMask(r: u8, g: u8, b: u8, a: u8);
    #[allow(clippy::too_many_arguments)]
    fn glCopyTexSubImage2D(target: u32, level: i32, x: i32, y: i32, from_x: i32, from_y: i32, width: i32, height: i32);
    #[allow(clippy::too_many_arguments)]
    fn glCopyTexSubImage3D(target: u32, level: i32, x: i32, y: i32, z: i32, from_x: i32, from_y: i32, width: i32, height: i32);
    fn glCullFace(face: u32);
    fn glDepthFunc(function: u32);
    fn glDepthMask(on: u8);
    fn glDepthRange(near: f64, far: f64);
    fn glDisable(what: u32);
    fn glEnable(what: u32);
    fn glDisableVertexAttribArray(at: u32);
    fn glEnableVertexAttribArray(at: u32);
    fn glDrawArrays(mode: u32, first: i32, count: i32);
    fn glDrawArraysInstanced(mode: u32, first: i32, count: i32, instances: i32);
    fn glDrawElements(mode: u32, count: i32, kind: u32, offset: usize);
    fn glDrawElementsInstanced(mode: u32, count: i32, kind: u32, offset: usize, instances: i32);
    fn glDrawBuffers(count: i32, buffers: *const u32);
    fn glReadBuffer(from: u32);
    fn glFlush();
    fn glFinish();
    fn glFrontFace(way: u32);
    fn glGenerateMipmap(target: u32);
    fn glLineWidth(width: f32);
    fn glPixelStorei(name: u32, value: i32);
    fn glPolygonOffset(factor: f32, units: f32);
    fn glRenderbufferStorage(target: u32, format: u32, width: i32, height: i32);
    fn glRenderbufferStorageMultisample(target: u32, samples: i32, format: u32, width: i32, height: i32);
    fn glSampleCoverage(value: f32, invert: u8);
    fn glScissor(x: i32, y: i32, width: i32, height: i32);
    fn glStencilFunc(function: u32, reference: i32, mask: u32);
    fn glStencilFuncSeparate(face: u32, function: u32, reference: i32, mask: u32);
    fn glStencilMask(mask: u32);
    fn glStencilMaskSeparate(face: u32, mask: u32);
    fn glStencilOp(fail: u32, depth_fail: u32, pass: u32);
    fn glStencilOpSeparate(face: u32, fail: u32, depth_fail: u32, pass: u32);
    fn glTexParameterf(target: u32, name: u32, value: f32);
    fn glTexParameteri(target: u32, name: u32, value: i32);
    fn glGetVertexAttribiv(at: u32, name: u32, into: *mut i32);
    fn glVertexAttribDivisor(at: u32, divisor: u32);
    fn glVertexAttribPointer(at: u32, size: i32, kind: u32, normalised: u8, stride: i32, offset: usize);
    fn glVertexAttribIPointer(at: u32, size: i32, kind: u32, stride: i32, offset: usize);
    fn glVertexAttrib1f(at: u32, x: f32);
    fn glVertexAttrib2f(at: u32, x: f32, y: f32);
    fn glVertexAttrib3f(at: u32, x: f32, y: f32, z: f32);
    fn glVertexAttrib4f(at: u32, x: f32, y: f32, z: f32, w: f32);
    fn glVertexAttrib1fv(at: u32, values: *const f32);
    fn glVertexAttrib2fv(at: u32, values: *const f32);
    fn glVertexAttrib3fv(at: u32, values: *const f32);
    fn glVertexAttrib4fv(at: u32, values: *const f32);
    fn glViewport(x: i32, y: i32, width: i32, height: i32);

    fn glGenBuffers(count: i32, names: *mut u32);
    fn glGenTextures(count: i32, names: *mut u32);
    fn glGenFramebuffers(count: i32, names: *mut u32);
    fn glGenRenderbuffers(count: i32, names: *mut u32);
    fn glGenVertexArrays(count: i32, names: *mut u32);
    fn glDeleteBuffers(count: i32, names: *const u32);
    fn glDeleteTextures(count: i32, names: *const u32);
    fn glDeleteFramebuffers(count: i32, names: *const u32);
    fn glDeleteRenderbuffers(count: i32, names: *const u32);
    fn glDeleteVertexArrays(count: i32, names: *const u32);
    fn glBindBuffer(target: u32, buffer: u32);
    fn glBindBufferBase(target: u32, index: u32, buffer: u32);
    fn glBindTexture(target: u32, texture: u32);
    fn glBindFramebuffer(target: u32, framebuffer: u32);
    fn glBindRenderbuffer(target: u32, renderbuffer: u32);
    fn glBindVertexArray(array: u32);
    fn glFramebufferTexture2D(target: u32, attachment: u32, face: u32, texture: u32, level: i32);
    fn glFramebufferTextureLayer(target: u32, attachment: u32, texture: u32, level: i32, layer: i32);
    fn glFramebufferRenderbuffer(target: u32, attachment: u32, kind: u32, renderbuffer: u32);
    fn glBufferData(target: u32, size: isize, data: *const c_void, usage: u32);
    fn glBufferSubData(target: u32, offset: isize, size: isize, data: *const c_void);
    #[allow(clippy::too_many_arguments)]
    fn glTexImage2D(target: u32, level: i32, internal: i32, w: i32, h: i32, border: i32, format: u32, kind: u32, data: *const c_void);
    #[allow(clippy::too_many_arguments)]
    fn glTexImage3D(target: u32, level: i32, internal: i32, w: i32, h: i32, d: i32, border: i32, format: u32, kind: u32, data: *const c_void);
    #[allow(clippy::too_many_arguments)]
    fn glTexSubImage2D(target: u32, level: i32, x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, data: *const c_void);
    #[allow(clippy::too_many_arguments)]
    fn glTexSubImage3D(target: u32, level: i32, x: i32, y: i32, z: i32, w: i32, h: i32, d: i32, format: u32, kind: u32, data: *const c_void);

    fn glCreateShader(kind: u32) -> u32;
    fn glShaderSource(shader: u32, count: i32, source: *const *const c_char, length: *const i32);
    fn glCompileShader(shader: u32);
    fn glDeleteShader(shader: u32);
    fn glGetShaderiv(shader: u32, name: u32, into: *mut i32);
    fn glGetShaderInfoLog(shader: u32, room: i32, length: *mut i32, into: *mut c_char);
    fn glCreateProgram() -> u32;
    fn glAttachShader(program: u32, shader: u32);
    fn glDetachShader(program: u32, shader: u32);
    fn glLinkProgram(program: u32);
    fn glUseProgram(program: u32);
    fn glDeleteProgram(program: u32);
    fn glGetProgramiv(program: u32, name: u32, into: *mut i32);
    fn glGetProgramInfoLog(program: u32, room: i32, length: *mut i32, into: *mut c_char);
    fn glBindAttribLocation(program: u32, at: u32, name: *const c_char);
    fn glGetAttribLocation(program: u32, name: *const c_char) -> i32;
    fn glGetUniformLocation(program: u32, name: *const c_char) -> i32;
    fn glGetUniformBlockIndex(program: u32, name: *const c_char) -> u32;
    fn glUniformBlockBinding(program: u32, index: u32, binding: u32);
    fn glGetActiveAttrib(program: u32, at: u32, room: i32, length: *mut i32, size: *mut i32, kind: *mut u32, name: *mut c_char);
    fn glGetActiveUniform(program: u32, at: u32, room: i32, length: *mut i32, size: *mut i32, kind: *mut u32, name: *mut c_char);

    fn glUniform1f(at: i32, x: f32);
    fn glUniform2f(at: i32, x: f32, y: f32);
    fn glUniform3f(at: i32, x: f32, y: f32, z: f32);
    fn glUniform4f(at: i32, x: f32, y: f32, z: f32, w: f32);
    fn glUniform1i(at: i32, x: i32);
    fn glUniform2i(at: i32, x: i32, y: i32);
    fn glUniform3i(at: i32, x: i32, y: i32, z: i32);
    fn glUniform4i(at: i32, x: i32, y: i32, z: i32, w: i32);
    fn glUniform1ui(at: i32, x: u32);
    fn glUniform2ui(at: i32, x: u32, y: u32);
    fn glUniform3ui(at: i32, x: u32, y: u32, z: u32);
    fn glUniform4ui(at: i32, x: u32, y: u32, z: u32, w: u32);
    fn glUniform1fv(at: i32, count: i32, values: *const f32);
    fn glUniform2fv(at: i32, count: i32, values: *const f32);
    fn glUniform3fv(at: i32, count: i32, values: *const f32);
    fn glUniform4fv(at: i32, count: i32, values: *const f32);
    fn glUniform1iv(at: i32, count: i32, values: *const i32);
    fn glUniform2iv(at: i32, count: i32, values: *const i32);
    fn glUniform3iv(at: i32, count: i32, values: *const i32);
    fn glUniform4iv(at: i32, count: i32, values: *const i32);
    fn glUniform1uiv(at: i32, count: i32, values: *const u32);
    fn glUniform2uiv(at: i32, count: i32, values: *const u32);
    fn glUniform3uiv(at: i32, count: i32, values: *const u32);
    fn glUniform4uiv(at: i32, count: i32, values: *const u32);
    fn glUniformMatrix2fv(at: i32, count: i32, transpose: u8, values: *const f32);
    fn glUniformMatrix3fv(at: i32, count: i32, transpose: u8, values: *const f32);
    fn glUniformMatrix4fv(at: i32, count: i32, transpose: u8, values: *const f32);
}

const GL_ARRAY_BUFFER_BINDING: u32 = 0x8894;
const GL_ELEMENT_ARRAY_BUFFER_BINDING: u32 = 0x8895;

fn is_bound(binding: u32) -> bool {
    let mut buffer = 0;
    // SAFETY: the context is current; a binding is one number
    unsafe { glGetIntegerv(binding, &mut buffer) };
    buffer != 0
}

const GL_VERTEX_ATTRIB_ARRAY_ENABLED: u32 = 0x8622;
const GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING: u32 = 0x889F;
/// More attributes than any driver has.
const MOST_ATTRIBUTES: u32 = 64;

/// One more than the highest attribute the scene ever switched on, so a draw asks only about those.
static ATTRIBUTES: AtomicU32 = AtomicU32::new(0);

/// Whether every attribute switched on has a buffer to read from.
fn attributes_have_buffers() -> bool {
    let asked = |at: u32, name: u32| {
        let mut value = 0;
        // SAFETY: the context is current; both names are one number, left alone for an attribute there is not
        unsafe { glGetVertexAttribiv(at, name, &mut value) };
        value != 0
    };
    (0..ATTRIBUTES.load(Ordering::Relaxed))
        .all(|at| !asked(at, GL_VERTEX_ATTRIB_ARRAY_ENABLED) || asked(at, GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING))
}

/// With no buffer bound these take an offset for an address. A core context should refuse that, but Mesa
/// goes there and crashes, and so does NVIDIA's driver on Windows for an attribute switched on that never
/// got a buffer; they do nothing instead, as in a browser.
mod from_buffers {
    use super::*;

    pub unsafe fn enable_attribute(at: u32) {
        if at < MOST_ATTRIBUTES {
            ATTRIBUTES.fetch_max(at + 1, Ordering::Relaxed);
            // SAFETY: as the caller promises
            unsafe { glEnableVertexAttribArray(at) };
        }
    }

    pub unsafe fn draw_arrays(mode: u32, first: i32, count: i32) {
        if attributes_have_buffers() {
            // SAFETY: as the caller promises; the vertices come from buffers
            unsafe { glDrawArrays(mode, first, count) };
        }
    }

    pub unsafe fn draw_arrays_instanced(mode: u32, first: i32, count: i32, instances: i32) {
        if attributes_have_buffers() {
            // SAFETY: as above
            unsafe { glDrawArraysInstanced(mode, first, count, instances) };
        }
    }

    pub unsafe fn draw_elements(mode: u32, count: i32, kind: u32, offset: usize) {
        if is_bound(GL_ELEMENT_ARRAY_BUFFER_BINDING) && attributes_have_buffers() {
            // SAFETY: as above; the offset is into a buffer
            unsafe { glDrawElements(mode, count, kind, offset) };
        }
    }

    pub unsafe fn draw_elements_instanced(mode: u32, count: i32, kind: u32, offset: usize, instances: i32) {
        if is_bound(GL_ELEMENT_ARRAY_BUFFER_BINDING) && attributes_have_buffers() {
            // SAFETY: as above
            unsafe { glDrawElementsInstanced(mode, count, kind, offset, instances) };
        }
    }

    pub unsafe fn attribute(at: u32, size: i32, kind: u32, normalised: u8, stride: i32, offset: usize) {
        if is_bound(GL_ARRAY_BUFFER_BINDING) {
            // SAFETY: as above
            unsafe { glVertexAttribPointer(at, size, kind, normalised, stride, offset) };
        }
    }

    pub unsafe fn whole_attribute(at: u32, size: i32, kind: u32, stride: i32, offset: usize) {
        if is_bound(GL_ARRAY_BUFFER_BINDING) {
            // SAFETY: as above
            unsafe { glVertexAttribIPointer(at, size, kind, stride, offset) };
        }
    }
}
use from_buffers::{
    attribute, draw_arrays, draw_arrays_instanced, draw_elements, draw_elements_instanced, enable_attribute, whole_attribute,
};

/// A number as JavaScript gives it, turned into what an OpenGL call takes.
trait FromJs {
    fn from_js(scope: &Scope, value: v8::Local<v8::Value>) -> Self;
}

impl FromJs for u32 {
    fn from_js(scope: &Scope, value: v8::Local<v8::Value>) -> u32 {
        value.uint32_value(scope).unwrap_or(0)
    }
}

impl FromJs for i32 {
    fn from_js(scope: &Scope, value: v8::Local<v8::Value>) -> i32 {
        value.int32_value(scope).unwrap_or(0)
    }
}

impl FromJs for f64 {
    fn from_js(scope: &Scope, value: v8::Local<v8::Value>) -> f64 {
        value.number_value(scope).unwrap_or(0.0)
    }
}

impl FromJs for f32 {
    fn from_js(scope: &Scope, value: v8::Local<v8::Value>) -> f32 {
        f64::from_js(scope, value) as f32
    }
}

/// OpenGL's booleans.
impl FromJs for u8 {
    fn from_js(scope: &Scope, value: v8::Local<v8::Value>) -> u8 {
        u8::from(value.boolean_value(scope))
    }
}

/// An offset into the bound buffer.
impl FromJs for usize {
    fn from_js(scope: &Scope, value: v8::Local<v8::Value>) -> usize {
        value.integer_value(scope).and_then(|offset| usize::try_from(offset).ok()).unwrap_or(0)
    }
}

/// The next argument, counted in `at`.
fn next<T: FromJs>(scope: &Scope, args: &Args, at: &mut i32) -> T {
    let value = T::from_js(scope, args.get(*at));
    *at += 1;
    value
}

fn text(scope: &Scope, value: v8::Local<v8::Value>) -> String {
    value.to_rust_string_lossy(scope)
}

fn c_text(scope: &Scope, value: v8::Local<v8::Value>) -> CString {
    CString::new(text(scope, value)).unwrap_or_default()
}

fn throw(scope: &Scope, why: &str) {
    if let Some(why) = v8::String::new(scope, why) {
        let error = v8::Exception::error(scope, why);
        scope.throw_exception(error);
    }
}

fn set(scope: &Scope, onto: v8::Local<v8::Object>, name: &str, value: v8::Local<v8::Value>) {
    if let Some(name) = v8::String::new(scope, name) {
        onto.set(scope, name.into(), value);
    }
}

/// The bytes of a typed array, read before any more JavaScript runs; None for anything else.
fn view<'s>(value: v8::Local<'s, v8::Value>) -> Option<(*const c_void, usize)> {
    let view = v8::Local::<v8::ArrayBufferView>::try_from(value).ok()?;
    let length = view.byte_length();
    // an empty or detached one has no address worth giving
    (length > 0).then(|| (view.data().cast_const(), length))
}

/// Numbers from a typed array of `T` (by its size alone) or a plain array.
fn numbers<T: FromJs + Copy>(scope: &Scope, value: v8::Local<v8::Value>) -> Vec<T> {
    let of_its_kind = value.is_float32_array() || value.is_int32_array() || value.is_uint32_array();
    if of_its_kind && let Some((data, bytes)) = view(value) {
        // SAFETY: a typed array of four-byte numbers is aligned to four, `T` is one of f32, i32 and
        // u32 (every use below), and nothing runs in JavaScript while it is copied
        return unsafe { std::slice::from_raw_parts(data.cast::<T>(), bytes / 4) }.to_vec();
    }
    let Ok(list) = v8::Local::<v8::Array>::try_from(value) else { return Vec::new() };
    (0..list.length()).filter_map(|at| list.get_index(scope, at)).map(|value| T::from_js(scope, value)).collect()
}

/// Functions taking only numbers, the same in WebGL and OpenGL.
macro_rules! plain {
    ($into:ident, $scope:ident, $($js:literal $gl:ident($($ty:ty),*);)*) => {{
        $({
            #[allow(unused_mut, unused_variables, unused_assignments)]
            fn call(scope: &mut Scope, args: Args, _: Ret) {
                let mut at = 0;
                // SAFETY: the helper's context is current; the numbers are OpenGL's to judge, and
                // offsets are into bound buffers, which a core context insists on
                unsafe { $gl($(next::<$ty>(scope, &args, &mut at)),*) };
            }
            add($scope, $into, $js, call);
        })*
        [$($js),*]
    }};
}

/// `uniform*v` calls and the like: (location, numbers), `$size` numbers each.
macro_rules! lists {
    ($into:ident, $scope:ident, $($js:literal $gl:ident $ty:ty, $size:literal;)*) => {{
        $({
            fn call(scope: &mut Scope, args: Args, _: Ret) {
                let values = numbers::<$ty>(scope, args.get(1));
                // SAFETY: as many numbers as are said to be there
                unsafe { $gl(i32::from_js(scope, args.get(0)), (values.len() / $size) as i32, values.as_ptr()) };
            }
            add($scope, $into, $js, call);
        })*
        [$($js),*]
    }};
}

macro_rules! matrices {
    ($into:ident, $scope:ident, $($js:literal $gl:ident $size:literal;)*) => {{
        $({
            fn call(scope: &mut Scope, args: Args, _: Ret) {
                let values = numbers::<f32>(scope, args.get(2));
                let transpose = u8::from_js(scope, args.get(1));
                // SAFETY: as many numbers as are said to be there
                unsafe { $gl(i32::from_js(scope, args.get(0)), (values.len() / $size) as i32, transpose, values.as_ptr()) };
            }
            add($scope, $into, $js, call);
        })*
        [$($js),*]
    }};
}

/// (attribute or buffer…, numbers) calls that read a fixed count: refused when fewer are given.
macro_rules! fixed {
    ($into:ident, $scope:ident, $($js:literal $gl:ident $size:literal;)*) => {{
        $({
            fn call(scope: &mut Scope, args: Args, _: Ret) {
                let values = numbers::<f32>(scope, args.get(1));
                if values.len() < $size {
                    return throw(scope, concat!($js, ": too few numbers"));
                }
                // SAFETY: at least the numbers it reads
                unsafe { $gl(u32::from_js(scope, args.get(0)), values.as_ptr()) };
            }
            add($scope, $into, $js, call);
        })*
        [$($js),*]
    }};
}

fn add(scope: &mut Scope, onto: v8::Local<v8::Object>, name: &str, call: impl v8::MapFnTo<v8::FunctionCallback>) {
    if let Some(function) = v8::Function::new(scope, call) {
        set(scope, onto, name, function.into());
    }
}

fn names<'s>(scope: &Scope<'s, '_>, names: &[&str]) -> v8::Local<'s, v8::Value> {
    let names: Vec<v8::Local<v8::Value>> = names.iter().filter_map(|name| Some(v8::String::new(scope, name)?.into())).collect();
    v8::Array::new_with_elements(scope, &names).into()
}

/// The object `host.js` is given as `native`.
pub(super) fn native<'s>(scope: &mut Scope<'s, '_>) -> v8::Local<'s, v8::Object> {
    let native = v8::Object::new(scope);
    let mut same = Vec::new();
    same.extend(plain! { native, scope,
        "activeTexture" glActiveTexture(u32);
        "blendColor" glBlendColor(f32, f32, f32, f32);
        "blendEquation" glBlendEquation(u32);
        "blendEquationSeparate" glBlendEquationSeparate(u32, u32);
        "blendFunc" glBlendFunc(u32, u32);
        "blendFuncSeparate" glBlendFuncSeparate(u32, u32, u32, u32);
        "blitFramebuffer" glBlitFramebuffer(i32, i32, i32, i32, i32, i32, i32, i32, u32, u32);
        "clear" glClear(u32);
        "clearColor" glClearColor(f32, f32, f32, f32);
        "clearDepth" glClearDepth(f64);
        "clearStencil" glClearStencil(i32);
        "colorMask" glColorMask(u8, u8, u8, u8);
        "copyTexSubImage2D" glCopyTexSubImage2D(u32, i32, i32, i32, i32, i32, i32, i32);
        "copyTexSubImage3D" glCopyTexSubImage3D(u32, i32, i32, i32, i32, i32, i32, i32, i32);
        "cullFace" glCullFace(u32);
        "depthFunc" glDepthFunc(u32);
        "depthMask" glDepthMask(u8);
        "depthRange" glDepthRange(f64, f64);
        "disable" glDisable(u32);
        "enable" glEnable(u32);
        "disableVertexAttribArray" glDisableVertexAttribArray(u32);
        "enableVertexAttribArray" enable_attribute(u32);
        "drawArrays" draw_arrays(u32, i32, i32);
        "drawArraysInstanced" draw_arrays_instanced(u32, i32, i32, i32);
        "drawElements" draw_elements(u32, i32, u32, usize);
        "drawElementsInstanced" draw_elements_instanced(u32, i32, u32, usize, i32);
        "flush" glFlush();
        "finish" glFinish();
        "frontFace" glFrontFace(u32);
        "generateMipmap" glGenerateMipmap(u32);
        "lineWidth" glLineWidth(f32);
        "polygonOffset" glPolygonOffset(f32, f32);
        "renderbufferStorage" glRenderbufferStorage(u32, u32, i32, i32);
        "renderbufferStorageMultisample" glRenderbufferStorageMultisample(u32, i32, u32, i32, i32);
        "sampleCoverage" glSampleCoverage(f32, u8);
        "scissor" glScissor(i32, i32, i32, i32);
        "stencilFunc" glStencilFunc(u32, i32, u32);
        "stencilFuncSeparate" glStencilFuncSeparate(u32, u32, i32, u32);
        "stencilMask" glStencilMask(u32);
        "stencilMaskSeparate" glStencilMaskSeparate(u32, u32);
        "stencilOp" glStencilOp(u32, u32, u32);
        "stencilOpSeparate" glStencilOpSeparate(u32, u32, u32, u32);
        "texParameterf" glTexParameterf(u32, u32, f32);
        "texParameteri" glTexParameteri(u32, u32, i32);
        "vertexAttribDivisor" glVertexAttribDivisor(u32, u32);
        "vertexAttribPointer" attribute(u32, i32, u32, u8, i32, usize);
        "vertexAttribIPointer" whole_attribute(u32, i32, u32, i32, usize);
        "vertexAttrib1f" glVertexAttrib1f(u32, f32);
        "vertexAttrib2f" glVertexAttrib2f(u32, f32, f32);
        "vertexAttrib3f" glVertexAttrib3f(u32, f32, f32, f32);
        "vertexAttrib4f" glVertexAttrib4f(u32, f32, f32, f32, f32);
        "viewport" glViewport(i32, i32, i32, i32);
    });
    same.extend(fixed! { native, scope,
        "vertexAttrib1fv" glVertexAttrib1fv 1;
        "vertexAttrib2fv" glVertexAttrib2fv 2;
        "vertexAttrib3fv" glVertexAttrib3fv 3;
        "vertexAttrib4fv" glVertexAttrib4fv 4;
    });
    add(scope, native, "checkFramebufferStatus", check_framebuffer);
    add(scope, native, "clearBufferfv", clear_buffer::<f32>);
    add(scope, native, "clearBufferiv", clear_buffer::<i32>);
    add(scope, native, "clearBufferuiv", clear_buffer::<u32>);
    same.extend(["checkFramebufferStatus", "clearBufferfv", "clearBufferiv", "clearBufferuiv"]);

    // numbers too, but `host.js` turns objects into them first, so they are not in `plain`
    let _ = plain! { native, scope,
        "bindBuffer" glBindBuffer(u32, u32);
        "bindBufferBase" glBindBufferBase(u32, u32, u32);
        "bindTexture" glBindTexture(u32, u32);
        "bindFramebuffer" glBindFramebuffer(u32, u32);
        "bindRenderbuffer" glBindRenderbuffer(u32, u32);
        "bindVertexArray" glBindVertexArray(u32);
        "framebufferTexture2D" glFramebufferTexture2D(u32, u32, u32, u32, i32);
        "framebufferTextureLayer" glFramebufferTextureLayer(u32, u32, u32, i32, i32);
        "framebufferRenderbuffer" glFramebufferRenderbuffer(u32, u32, u32, u32);
        "readBuffer" glReadBuffer(u32);
        "pixelStorei" glPixelStorei(u32, i32);
        "compileShader" glCompileShader(u32);
        "deleteShader" glDeleteShader(u32);
        "attachShader" glAttachShader(u32, u32);
        "detachShader" glDetachShader(u32, u32);
        "linkProgram" glLinkProgram(u32);
        "useProgram" glUseProgram(u32);
        "deleteProgram" glDeleteProgram(u32);
        "uniformBlockBinding" glUniformBlockBinding(u32, u32, u32);
    };

    let mut uniforms = Vec::new();
    uniforms.extend(plain! { native, scope,
        "uniform1f" glUniform1f(i32, f32);
        "uniform2f" glUniform2f(i32, f32, f32);
        "uniform3f" glUniform3f(i32, f32, f32, f32);
        "uniform4f" glUniform4f(i32, f32, f32, f32, f32);
        "uniform1i" glUniform1i(i32, i32);
        "uniform2i" glUniform2i(i32, i32, i32);
        "uniform3i" glUniform3i(i32, i32, i32, i32);
        "uniform4i" glUniform4i(i32, i32, i32, i32, i32);
        "uniform1ui" glUniform1ui(i32, u32);
        "uniform2ui" glUniform2ui(i32, u32, u32);
        "uniform3ui" glUniform3ui(i32, u32, u32, u32);
        "uniform4ui" glUniform4ui(i32, u32, u32, u32, u32);
    });
    uniforms.extend(lists! { native, scope,
        "uniform1fv" glUniform1fv f32, 1;
        "uniform2fv" glUniform2fv f32, 2;
        "uniform3fv" glUniform3fv f32, 3;
        "uniform4fv" glUniform4fv f32, 4;
        "uniform1iv" glUniform1iv i32, 1;
        "uniform2iv" glUniform2iv i32, 2;
        "uniform3iv" glUniform3iv i32, 3;
        "uniform4iv" glUniform4iv i32, 4;
        "uniform1uiv" glUniform1uiv u32, 1;
        "uniform2uiv" glUniform2uiv u32, 2;
        "uniform3uiv" glUniform3uiv u32, 3;
        "uniform4uiv" glUniform4uiv u32, 4;
    });
    uniforms.extend(matrices! { native, scope,
        "uniformMatrix2fv" glUniformMatrix2fv 4;
        "uniformMatrix3fv" glUniformMatrix3fv 9;
        "uniformMatrix4fv" glUniformMatrix4fv 16;
    });
    let (same, uniforms) = (names(scope, &same), names(scope, &uniforms));
    set(scope, native, "plain", same);
    set(scope, native, "uniforms", uniforms);

    add(scope, native, "log", |scope: &mut Scope, args: Args, _: Ret| eprintln!("{}", text(scope, args.get(0))));
    add(scope, native, "now", now);
    add(scope, native, "make", make);
    add(scope, native, "remove", remove);
    add(scope, native, "getError", |_: &mut Scope, _: Args, mut ret: Ret| {
        // SAFETY: the context is current
        ret.set_uint32(unsafe { glGetError() });
    });
    add(scope, native, "getIntegers", get_integers);
    add(scope, native, "drawBuffers", draw_buffers);
    add(scope, native, "bufferSize", buffer_size);
    add(scope, native, "bufferData", buffer_data);
    add(scope, native, "bufferSubData", buffer_sub_data);
    add(scope, native, "texImage2D", tex_image_2d);
    add(scope, native, "texImage3D", tex_image_3d);
    add(scope, native, "texSubImage2D", tex_sub_image_2d);
    add(scope, native, "texSubImage3D", tex_sub_image_3d);
    add(scope, native, "createShader", |scope: &mut Scope, args: Args, mut ret: Ret| {
        // SAFETY: the context is current
        ret.set_uint32(unsafe { glCreateShader(u32::from_js(scope, args.get(0))) });
    });
    add(scope, native, "createProgram", |_: &mut Scope, _: Args, mut ret: Ret| {
        // SAFETY: the context is current
        ret.set_uint32(unsafe { glCreateProgram() });
    });
    add(scope, native, "shaderSource", shader_source);
    add(scope, native, "getShaderiv", |scope: &mut Scope, args: Args, mut ret: Ret| {
        let mut value = 0;
        // SAFETY: every shader parameter is one number
        unsafe { glGetShaderiv(u32::from_js(scope, args.get(0)), u32::from_js(scope, args.get(1)), &mut value) };
        ret.set_int32(value);
    });
    add(scope, native, "getProgramiv", get_program);
    add(scope, native, "getShaderInfoLog", shader_log);
    add(scope, native, "getProgramInfoLog", program_log);
    add(scope, native, "bindAttribLocation", |scope: &mut Scope, args: Args, _: Ret| {
        let name = c_text(scope, args.get(2));
        // SAFETY: the name ends in 0 and is copied
        unsafe { glBindAttribLocation(u32::from_js(scope, args.get(0)), u32::from_js(scope, args.get(1)), name.as_ptr()) };
    });
    add(scope, native, "getAttribLocation", |scope: &mut Scope, args: Args, mut ret: Ret| {
        let name = c_text(scope, args.get(1));
        // SAFETY: the name ends in 0
        ret.set_int32(unsafe { glGetAttribLocation(u32::from_js(scope, args.get(0)), name.as_ptr()) });
    });
    add(scope, native, "getUniformLocation", |scope: &mut Scope, args: Args, mut ret: Ret| {
        let name = c_text(scope, args.get(1));
        // SAFETY: the name ends in 0
        ret.set_int32(unsafe { glGetUniformLocation(u32::from_js(scope, args.get(0)), name.as_ptr()) });
    });
    add(scope, native, "getUniformBlockIndex", |scope: &mut Scope, args: Args, mut ret: Ret| {
        let name = c_text(scope, args.get(1));
        // SAFETY: the name ends in 0
        ret.set_uint32(unsafe { glGetUniformBlockIndex(u32::from_js(scope, args.get(0)), name.as_ptr()) });
    });
    add(scope, native, "getActive", get_active);
    native
}

fn now(_: &mut Scope, _: Args, mut ret: Ret) {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    ret.set_double(START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0);
}

fn check_framebuffer(scope: &mut Scope, args: Args, mut ret: Ret) {
    // SAFETY: the context is current
    ret.set_uint32(unsafe { glCheckFramebufferStatus(u32::from_js(scope, args.get(0))) });
}

/// What `clearBuffer*v` clears to: its numbers' type.
trait Clears: FromJs + Copy + Default {
    /// # Safety
    /// `values` holds four numbers, the most any buffer takes; the context is current.
    unsafe fn clear(buffer: u32, index: i32, values: *const Self);
}

impl Clears for f32 {
    unsafe fn clear(buffer: u32, index: i32, values: *const f32) {
        // SAFETY: as the caller promises
        unsafe { glClearBufferfv(buffer, index, values) }
    }
}

impl Clears for i32 {
    unsafe fn clear(buffer: u32, index: i32, values: *const i32) {
        // SAFETY: as the caller promises
        unsafe { glClearBufferiv(buffer, index, values) }
    }
}

impl Clears for u32 {
    unsafe fn clear(buffer: u32, index: i32, values: *const u32) {
        // SAFETY: as the caller promises
        unsafe { glClearBufferuiv(buffer, index, values) }
    }
}

fn clear_buffer<T: Clears>(scope: &mut Scope, args: Args, _: Ret) {
    let mut values = numbers::<T>(scope, args.get(2));
    values.resize(4, T::default());
    // SAFETY: four numbers
    unsafe { T::clear(u32::from_js(scope, args.get(0)), i32::from_js(scope, args.get(1)), values.as_ptr()) };
}

fn make(scope: &mut Scope, args: Args, mut ret: Ret) {
    let mut name = 0;
    // SAFETY: one name each
    unsafe {
        match text(scope, args.get(0)).as_str() {
            "Buffer" => glGenBuffers(1, &mut name),
            "Texture" => glGenTextures(1, &mut name),
            "Framebuffer" => glGenFramebuffers(1, &mut name),
            "Renderbuffer" => glGenRenderbuffers(1, &mut name),
            _ => glGenVertexArrays(1, &mut name),
        }
    }
    ret.set_uint32(name);
}

fn remove(scope: &mut Scope, args: Args, _: Ret) {
    let name = u32::from_js(scope, args.get(1));
    // SAFETY: one name each; OpenGL ignores names it doesn't know
    unsafe {
        match text(scope, args.get(0)).as_str() {
            "Buffer" => glDeleteBuffers(1, &name),
            "Texture" => glDeleteTextures(1, &name),
            "Framebuffer" => glDeleteFramebuffers(1, &name),
            "Renderbuffer" => glDeleteRenderbuffers(1, &name),
            _ => glDeleteVertexArrays(1, &name),
        }
    }
}

fn get_integers(scope: &mut Scope, args: Args, mut ret: Ret) {
    // room for the longest lists (compressed formats), though only boxes are read whole
    let mut values = [0i32; 256];
    // SAFETY: no list WebGL2 names is longer
    unsafe { glGetIntegerv(u32::from_js(scope, args.get(0)), values.as_mut_ptr()) };
    let values: Vec<v8::Local<v8::Value>> = values[..4].iter().map(|value| v8::Integer::new(scope, *value).into()).collect();
    ret.set(v8::Array::new_with_elements(scope, &values).into());
}

fn draw_buffers(scope: &mut Scope, args: Args, _: Ret) {
    let list = numbers::<u32>(scope, args.get(0));
    // SAFETY: as many as are there
    unsafe { glDrawBuffers(list.len() as i32, list.as_ptr()) };
}

fn buffer_size(scope: &mut Scope, args: Args, _: Ret) {
    let size = isize::try_from(usize::from_js(scope, args.get(1))).unwrap_or(0);
    // SAFETY: no data: OpenGL makes room only
    unsafe { glBufferData(u32::from_js(scope, args.get(0)), size, std::ptr::null(), u32::from_js(scope, args.get(2))) };
}

fn buffer_data(scope: &mut Scope, args: Args, _: Ret) {
    let (data, length) = view(args.get(1)).unwrap_or((std::ptr::null(), 0));
    // SAFETY: `data` holds `length` bytes, copied before this returns
    unsafe { glBufferData(u32::from_js(scope, args.get(0)), length as isize, data, u32::from_js(scope, args.get(2))) };
}

fn buffer_sub_data(scope: &mut Scope, args: Args, _: Ret) {
    let Some((data, length)) = view(args.get(2)) else { return };
    let offset = isize::try_from(usize::from_js(scope, args.get(1))).unwrap_or(0);
    // SAFETY: as `buffer_data`; OpenGL refuses a range past the buffer's end
    unsafe { glBufferSubData(u32::from_js(scope, args.get(0)), offset, length as isize, data) };
}

/// Bytes a pixel of `format` and `kind` takes in memory; None for a pair not known here.
fn pixel_bytes(format: u32, kind: u32) -> Option<usize> {
    let packed = match kind {
        // UNSIGNED_SHORT_4_4_4_4, _5_5_5_1, _5_6_5
        0x8033 | 0x8034 | 0x8363 => Some(2),
        // UNSIGNED_INT_2_10_10_10_REV, _10F_11F_11F_REV, _5_9_9_9_REV, _24_8
        0x8368 | 0x8C3B | 0x8C3E | 0x84FA => Some(4),
        // FLOAT_32_UNSIGNED_INT_24_8_REV
        0x8DAD => Some(8),
        _ => None,
    };
    if packed.is_some() {
        return packed;
    }
    let channels = match format {
        // RED, RED_INTEGER, DEPTH_COMPONENT, ALPHA, LUMINANCE
        0x1903 | 0x8D94 | 0x1902 | 0x1906 | 0x1909 => 1,
        // RG, RG_INTEGER, LUMINANCE_ALPHA
        0x8227 | 0x8228 | 0x190A => 2,
        // RGB, RGB_INTEGER
        0x1907 | 0x8D98 => 3,
        // RGBA, RGBA_INTEGER
        0x1908 | 0x8D99 => 4,
        _ => return None,
    };
    let each = match kind {
        // BYTE, UNSIGNED_BYTE
        0x1400 | 0x1401 => 1,
        // SHORT, UNSIGNED_SHORT, HALF_FLOAT
        0x1402 | 0x1403 | 0x140B => 2,
        // INT, UNSIGNED_INT, FLOAT
        0x1404..=0x1406 => 4,
        _ => return None,
    };
    Some(channels * each)
}

/// The pixels argument of a texture call, checked to hold the whole picture: null for none.
fn picture(value: v8::Local<v8::Value>, size: [i32; 3], format: u32, kind: u32) -> Result<*const c_void, &'static str> {
    if value.is_null_or_undefined() {
        return Ok(std::ptr::null());
    }
    let integer = |name: u32| {
        let mut value = 0;
        // SAFETY: each is one number
        unsafe { glGetIntegerv(name, &mut value) };
        value.max(0) as usize
    };
    // GL_UNPACK_ROW_LENGTH, _IMAGE_HEIGHT, _SKIP_ROWS, _SKIP_PIXELS, _SKIP_IMAGES, _ALIGNMENT
    let [row_length, image_height, skip_rows, skip_pixels, skip_images, alignment] =
        [0x0CF2, 0x806E, 0x0CF3, 0x0CF4, 0x806D, 0x0CF5].map(integer);
    let [width, height, depth] = size.map(|side| side.max(0) as usize);
    let pixel = pixel_bytes(format, kind).ok_or("a texture format this app does not know")?;
    let row = (if row_length > 0 { row_length } else { width }).checked_mul(pixel).map(|row| row.next_multiple_of(alignment.max(1)));
    let rows = if image_height > 0 { image_height } else { height };
    // the last row needs no padding after it
    let need = || -> Option<usize> {
        let whole = (skip_images + depth.checked_sub(1)?).checked_mul(rows)?.checked_add(skip_rows + height.checked_sub(1)?)?;
        whole.checked_mul(row?)?.checked_add((skip_pixels + width).checked_mul(pixel)?)
    };
    match (view(value), need()) {
        (Some((data, length)), Some(need)) if length >= need => Ok(data),
        _ => Err("a texture's data is smaller than its size"),
    }
}

fn tex_image_2d(scope: &mut Scope, args: Args, _: Ret) {
    let [target, format, kind] = [0, 5, 6].map(|at| u32::from_js(scope, args.get(at)));
    let [level, internal, w, h] = [1, 2, 3, 4].map(|at| i32::from_js(scope, args.get(at)));
    match picture(args.get(7), [w, h, 1], format, kind) {
        // SAFETY: the data holds the whole picture, copied before this returns
        Ok(data) => unsafe { glTexImage2D(target, level, internal, w, h, 0, format, kind, data) },
        Err(why) => throw(scope, why),
    }
}

fn tex_image_3d(scope: &mut Scope, args: Args, _: Ret) {
    let [target, format, kind] = [0, 6, 7].map(|at| u32::from_js(scope, args.get(at)));
    let [level, internal, w, h, d] = [1, 2, 3, 4, 5].map(|at| i32::from_js(scope, args.get(at)));
    match picture(args.get(8), [w, h, d], format, kind) {
        // SAFETY: as `tex_image_2d`
        Ok(data) => unsafe { glTexImage3D(target, level, internal, w, h, d, 0, format, kind, data) },
        Err(why) => throw(scope, why),
    }
}

fn tex_sub_image_2d(scope: &mut Scope, args: Args, _: Ret) {
    let [target, format, kind] = [0, 6, 7].map(|at| u32::from_js(scope, args.get(at)));
    let [level, x, y, w, h] = [1, 2, 3, 4, 5].map(|at| i32::from_js(scope, args.get(at)));
    match picture(args.get(8), [w, h, 1], format, kind) {
        Ok(data) if data.is_null() => {}
        // SAFETY: as `tex_image_2d`
        Ok(data) => unsafe { glTexSubImage2D(target, level, x, y, w, h, format, kind, data) },
        Err(why) => throw(scope, why),
    }
}

fn tex_sub_image_3d(scope: &mut Scope, args: Args, _: Ret) {
    let [target, format, kind] = [0, 8, 9].map(|at| u32::from_js(scope, args.get(at)));
    let [level, x, y, z, w, h, d] = [1, 2, 3, 4, 5, 6, 7].map(|at| i32::from_js(scope, args.get(at)));
    match picture(args.get(10), [w, h, d], format, kind) {
        Ok(data) if data.is_null() => {}
        // SAFETY: as `tex_image_2d`
        Ok(data) => unsafe { glTexSubImage3D(target, level, x, y, z, w, h, d, format, kind, data) },
        Err(why) => throw(scope, why),
    }
}

fn shader_source(scope: &mut Scope, args: Args, _: Ret) {
    let source = c_text(scope, args.get(1));
    // SAFETY: one source ending in 0, copied before this returns
    unsafe { glShaderSource(u32::from_js(scope, args.get(0)), 1, &source.as_ptr(), std::ptr::null()) };
}

fn get_program(scope: &mut Scope, args: Args, mut ret: Ret) {
    // room for the one parameter that is a list (a compute shader's size, not in 4.1)
    let mut value = [0; 4];
    // SAFETY: no program parameter is longer
    unsafe { glGetProgramiv(u32::from_js(scope, args.get(0)), u32::from_js(scope, args.get(1)), value.as_mut_ptr()) };
    ret.set_int32(value[0]);
}

fn give_text(scope: &Scope, bytes: &[u8], ret: &mut Ret) {
    let text = String::from_utf8_lossy(bytes);
    if let Some(text) = v8::String::new(scope, text.trim_end_matches('\0').trim()) {
        ret.set(text.into());
    }
}

fn shader_log(scope: &mut Scope, args: Args, mut ret: Ret) {
    let (shader, mut length) = (u32::from_js(scope, args.get(0)), 0);
    // SAFETY: as long as OpenGL says the log is
    let log = unsafe {
        glGetShaderiv(shader, GL_INFO_LOG_LENGTH, &mut length);
        let mut log = vec![0u8; length.max(1) as usize];
        glGetShaderInfoLog(shader, log.len() as i32, std::ptr::null_mut(), log.as_mut_ptr().cast());
        log
    };
    give_text(scope, &log, &mut ret);
}

fn program_log(scope: &mut Scope, args: Args, mut ret: Ret) {
    let (program, mut length) = (u32::from_js(scope, args.get(0)), 0);
    // SAFETY: as long as OpenGL says the log is
    let log = unsafe {
        glGetProgramiv(program, GL_INFO_LOG_LENGTH, &mut length);
        let mut log = vec![0u8; length.max(1) as usize];
        glGetProgramInfoLog(program, log.len() as i32, std::ptr::null_mut(), log.as_mut_ptr().cast());
        log
    };
    give_text(scope, &log, &mut ret);
}

/// A program's uniform (first argument true) or attribute, as WebGL's `{name, size, type}`.
fn get_active(scope: &mut Scope, args: Args, mut ret: Ret) {
    let uniform = args.get(0).boolean_value(scope);
    let (program, at) = (u32::from_js(scope, args.get(1)), u32::from_js(scope, args.get(2)));
    let (mut name, mut length, mut size, mut kind) = ([0u8; 256], 0, 0, 0);
    let call = if uniform { glGetActiveUniform } else { glGetActiveAttrib };
    // SAFETY: a name is cut to the room given
    unsafe { call(program, at, name.len() as i32, &mut length, &mut size, &mut kind, name.as_mut_ptr().cast()) };
    let name = String::from_utf8_lossy(&name[..(length.max(0) as usize).min(name.len())]).into_owned();
    let active = v8::Object::new(scope);
    if let Some(name) = v8::String::new(scope, &name) {
        set(scope, active, "name", name.into());
    }
    let (size, kind) = (v8::Integer::new(scope, size), v8::Integer::new_from_unsigned(scope, kind));
    set(scope, active, "size", size.into());
    set(scope, active, "type", kind.into());
    ret.set(active.into());
}

/// Sets what WebGL has always on and OpenGL asks for, once per context.
pub(super) fn as_webgl() {
    let mut array = 0;
    // SAFETY: the context is current
    unsafe {
        glEnable(GL_PROGRAM_POINT_SIZE);
        glEnable(GL_TEXTURE_CUBE_MAP_SEAMLESS);
        // only sRGB textures drawn into are encoded, as in WebGL; the canvas is not one
        glEnable(GL_FRAMEBUFFER_SRGB);
        glGenVertexArrays(1, &mut array);
        glBindVertexArray(array);
    }
}

/// What the scene draws into as its canvas: antialiased, with depth and stencil.
pub(super) struct Canvas {
    pub framebuffer: u32,
    colour: u32,
    depth: u32,
    width: i32,
    height: i32,
}

impl Canvas {
    pub(super) fn new(width: u32, height: u32) -> Result<Canvas, String> {
        let mut canvas = Canvas { framebuffer: 0, colour: 0, depth: 0, width: width as i32, height: height as i32 };
        // SAFETY: the context is current
        let status = unsafe {
            glGenFramebuffers(1, &mut canvas.framebuffer);
            glBindFramebuffer(GL_FRAMEBUFFER, canvas.framebuffer);
            for (into, format, at) in [
                (&mut canvas.colour, GL_RGBA8, GL_COLOR_ATTACHMENT0),
                (&mut canvas.depth, GL_DEPTH24_STENCIL8, GL_DEPTH_STENCIL_ATTACHMENT),
            ] {
                glGenRenderbuffers(1, into);
                glBindRenderbuffer(GL_RENDERBUFFER, *into);
                glRenderbufferStorageMultisample(GL_RENDERBUFFER, SAMPLES, format, canvas.width, canvas.height);
                glFramebufferRenderbuffer(GL_FRAMEBUFFER, at, GL_RENDERBUFFER, *into);
            }
            glBindRenderbuffer(GL_RENDERBUFFER, 0);
            glCheckFramebufferStatus(GL_FRAMEBUFFER)
        };
        if status == GL_FRAMEBUFFER_COMPLETE { Ok(canvas) } else { Err(format!("the scene's canvas is incomplete ({status:#x})")) }
    }

    /// Copies the finished picture into the framebuffer `to`, of the same size.
    pub(super) fn resolve(&self, to: u32) {
        // SAFETY: the context is current; a blit is cut by the scissor the scene may have left on
        unsafe {
            glDisable(GL_SCISSOR_TEST);
            glBindFramebuffer(GL_READ_FRAMEBUFFER, self.framebuffer);
            glReadBuffer(GL_COLOR_ATTACHMENT0);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, to);
            glBlitFramebuffer(0, 0, self.width, self.height, 0, 0, self.width, self.height, GL_COLOR_BUFFER_BIT, GL_NEAREST);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: the context that made them is still current
        unsafe {
            glDeleteFramebuffers(1, &self.framebuffer);
            glDeleteRenderbuffers(1, &self.colour);
            glDeleteRenderbuffers(1, &self.depth);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pixel_bytes;

    #[test]
    fn a_pixel_takes_what_its_format_and_type_say() {
        const RGBA: u32 = 0x1908;
        assert_eq!(pixel_bytes(RGBA, 0x1401), Some(4));
        assert_eq!(pixel_bytes(RGBA, 0x140B), Some(8));
        assert_eq!(pixel_bytes(0x1903, 0x1406), Some(4));
        assert_eq!(pixel_bytes(RGBA, 0x8033), Some(2));
        assert_eq!(pixel_bytes(RGBA, 0), None);
    }
}
