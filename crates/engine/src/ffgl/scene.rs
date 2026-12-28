//! three.js scenes (`.three.js` files, from 2026-12-28): a source like an FFGL one, in a helper of its
//! own, but a JavaScript module instead of a program library. V8 runs it with the three.js that comes
//! with the app, whose WebGL2 is the helper's OpenGL (`host.js`, `webgl.rs`); no browser.
//!
//! The file is a module exporting `inputs` (a list in ISF's words), `create({THREE, renderer, width,
//! height, inputs})`, `update(state, {time, delta, frame, width, height, inputs})`, `render(state)`,
//! and maybe `resize(state, {width, height})`. That is what one scene made for "ISF Browser" does; no
//! public description of the format was found.
//!
//! The scene reaches nothing but three.js and OpenGL: there are no files, no network, no timers and no
//! page, and an `import` of anything but `three` is refused.
use super::{ParamInfo, PluginInfo, PluginKind};
use std::path::Path;

mod webgl;

const HOST: &str = include_str!("scene/host.js");
/// WebGL2's constants, from TypeScript's `lib.dom.d.ts`.
const CONSTANTS: &str = include_str!("scene/constants.json");
/// three.js r170 (MIT, `three.LICENSE`), the version the format names.
const THREE: &str = include_str!("scene/three.module.min.js");

/// A loaded scene. Fields drop in order: what V8 holds before V8 itself.
pub(super) struct Scene {
    pub info: PluginInfo,
    size: v8::Global<v8::Function>,
    frame: v8::Global<v8::Function>,
    canvas: Option<webgl::Canvas>,
    /// This frame's values in the scene's own terms, and its time.
    values: Vec<f32>,
    time: f64,
    context: v8::Global<v8::Context>,
    isolate: v8::OwnedIsolate,
}

/// three.js as a module, for `import … from 'three'` while a scene is linked.
struct Three(v8::Global<v8::Module>);

fn js<'s>(scope: &v8::PinScope<'s, '_>, text: &str) -> Result<v8::Local<'s, v8::String>, String> {
    v8::String::new(scope, text).ok_or_else(|| "the scene is too long".to_string())
}

/// Runs `work`; what it threw in words when it gives None.
macro_rules! caught {
    ($scope:ident, $work:expr) => {{
        v8::tc_scope!(let $scope, $scope);
        match $work {
            Some(value) => Ok(value),
            None => {
                let thrown = $scope.exception().map(|thrown| thrown.to_rust_string_lossy($scope)).unwrap_or_default();
                let line = $scope.message().and_then(|message| Some((message.get_script_resource_name($scope)?, message.get_line_number($scope)?)));
                Err(match line {
                    // a line of the app's own `host.js`, which has no name, tells the scene's maker nothing
                    Some((file, line)) if file.is_string() => format!("{thrown} ({}:{line})", file.to_rust_string_lossy($scope)),
                    _ => thrown,
                })
            }
        }
    }};
}

fn compile<'s>(scope: &mut v8::PinScope<'s, '_>, name: &str, source: &str) -> Result<v8::Local<'s, v8::Module>, String> {
    let (name, source) = (js(scope, name)?, js(scope, source)?);
    let origin = v8::ScriptOrigin::new(scope, name.into(), 0, 0, false, -1, None, false, false, true, None);
    let mut source = v8::script_compiler::Source::new(source, Some(&origin));
    caught!(scope, v8::script_compiler::compile_module(scope, &mut source))
}

/// Links and runs `module`; what it exports.
fn evaluate<'s>(scope: &mut v8::PinScope<'s, '_>, module: v8::Local<'s, v8::Module>) -> Result<v8::Local<'s, v8::Value>, String> {
    caught!(scope, module.instantiate_module(scope, resolve))?;
    let done = caught!(scope, module.evaluate(scope))?;
    scope.perform_microtask_checkpoint();
    if module.get_status() == v8::ModuleStatus::Errored {
        return Err(module.get_exception().to_rust_string_lossy(scope));
    }
    if v8::Local::<v8::Promise>::try_from(done).is_ok_and(|done| done.state() == v8::PromiseState::Pending) {
        return Err("the scene waits for something while it loads, which never comes here".into());
    }
    Ok(module.get_module_namespace())
}

fn resolve<'s>(
    context: v8::Local<'s, v8::Context>,
    specifier: v8::Local<'s, v8::String>,
    _: v8::Local<'s, v8::FixedArray>,
    _: v8::Local<'s, v8::Module>,
) -> Option<v8::Local<'s, v8::Module>> {
    v8::callback_scope!(unsafe scope, context);
    let wanted = specifier.to_rust_string_lossy(scope);
    let three = scope.get_slot::<Three>().map(|three| three.0.clone());
    if wanted == "three"
        && let Some(three) = three
    {
        return Some(v8::Local::new(scope, three));
    }
    let why = v8::String::new(scope, &format!("the scene imports '{wanted}', and only 'three' comes with the app"))?;
    let error = v8::Exception::error(scope, why);
    scope.throw_exception(error);
    None
}

impl Scene {
    /// Loads the scene in `file` and reads its inputs. A context is current.
    pub(super) fn load(file: &Path) -> Result<Scene, String> {
        let source = std::fs::read_to_string(file).map_err(|e| format!("could not load {}: {e}", file.display()))?;
        let file = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let platform = v8::new_default_platform(0, false).make_shared();
        v8::V8::initialize_platform(platform);
        v8::V8::initialize();
        #[cfg(windows)]
        webgl::load(&super::wgl::find)?;
        #[cfg(target_os = "linux")]
        webgl::load(&super::egl::find)?;
        webgl::as_webgl();
        let mut isolate = v8::Isolate::new(v8::CreateParams::default());
        let (context, size, frame, params) = {
            v8::scope!(let scope, &mut isolate);
            let context = v8::Context::new(scope, Default::default());
            let scope = &mut v8::ContextScope::new(scope, context);

            let three = compile(scope, "three", THREE)?;
            let library = evaluate(scope, three)?;
            let kept = Three(v8::Global::new(scope, three));
            scope.set_slot(kept);

            let constants = js(scope, CONSTANTS)?;
            let constants = v8::json::parse(scope, constants).ok_or("WebGL's constants do not read")?;
            let host = js(scope, HOST)?;
            let host = caught!(scope, v8::Script::compile(scope, host, None).and_then(|host| host.run(scope)))?;
            let native = webgl::native(scope);
            let host = call(scope, host, &[native.into(), constants])?;
            let host = v8::Local::<v8::Object>::try_from(host).map_err(|_| "the scene's host did not start")?;
            let part = |name: &str| -> Result<v8::Local<v8::Value>, String> {
                let key = js(scope, name)?;
                host.get(scope, key.into()).ok_or_else(|| format!("the scene's host has no {name}"))
            };
            let (load, size, frame) = (part("load")?, part("size")?, part("frame")?);

            let scene = compile(scope, &file, &source)?;
            let scene = evaluate(scope, scene)?;
            let params = call(scope, load, &[library, scene])?.to_rust_string_lossy(scope);
            let function = |value| v8::Local::<v8::Function>::try_from(value).map_err(|_| "the scene's host is broken".to_string());
            let (size, frame) = (function(size)?, function(frame)?);
            (v8::Global::new(scope, context), v8::Global::new(scope, size), v8::Global::new(scope, frame), params)
        };
        let mut params: Vec<ParamInfo> = serde_json::from_str(&params).map_err(|e| format!("the scene's inputs do not read: {e}"))?;
        for param in &mut params {
            param.default = param.kind.from_plugin(param.default);
        }
        // `load` is given only files with the extension, in whatever case
        let name = file[..file.len().saturating_sub(super::SCENE_EXTENSION.len())].replace('_', " ");
        let info = PluginInfo { name, id: "3js".into(), kind: PluginKind::Source, params };
        Ok(Scene { info, size, frame, canvas: None, values: Vec::new(), time: 0.0, context, isolate })
    }

    /// Makes the canvas `width` × `height`, and the scene with it the first time.
    pub(super) fn instantiate(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.canvas = None;
        let canvas = webgl::Canvas::new(width, height)?;
        let numbers = [canvas.framebuffer, width, height].map(f64::from);
        self.canvas = Some(canvas);
        let size = self.size.clone();
        self.run(&size, &numbers)
    }

    /// The next frame's values (the show's 0..1) and time.
    pub(super) fn set(&mut self, values: &[f32], seconds: f64) {
        self.values = self.info.params.iter().zip(values).map(|(param, value)| param.kind.to_plugin(*value)).collect();
        self.time = seconds;
    }

    /// Draws a frame into the framebuffer `to`, of the canvas' size.
    pub(super) fn process(&mut self, to: u32) -> Result<(), String> {
        let numbers: Vec<f64> = std::iter::once(self.time).chain(self.values.iter().map(|value| f64::from(*value))).collect();
        let frame = self.frame.clone();
        self.run(&frame, &numbers)?;
        self.canvas.as_ref().ok_or("a frame before its size")?.resolve(to);
        Ok(())
    }

    fn run(&mut self, function: &v8::Global<v8::Function>, numbers: &[f64]) -> Result<(), String> {
        v8::scope!(let scope, &mut self.isolate);
        let context = v8::Local::new(scope, &self.context);
        let scope = &mut v8::ContextScope::new(scope, context);
        let function = v8::Local::new(scope, function);
        let numbers: Vec<v8::Local<v8::Value>> = numbers.iter().map(|number| v8::Number::new(scope, *number).into()).collect();
        call(scope, function.into(), &numbers)?;
        // an async `create` goes on here
        scope.perform_microtask_checkpoint();
        Ok(())
    }
}

fn call<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    function: v8::Local<'s, v8::Value>,
    args: &[v8::Local<'s, v8::Value>],
) -> Result<v8::Local<'s, v8::Value>, String> {
    let function = v8::Local::<v8::Function>::try_from(function).map_err(|_| "the scene's host is broken")?;
    let this = v8::undefined(scope).into();
    caught!(scope, function.call(scope, this, args))
}
