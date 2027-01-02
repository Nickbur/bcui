// Added to bcui by Mykola Burakov; not part of GPUI.

//! Draws a scene without showing a window and reads back its pixels, with the renderer that
//! windows on this platform use: Metal on macOS, Direct3D 11 on Windows and wgpu on Linux.

#![allow(dead_code, reason = "each test file uses its own part")]

use anyhow::Result;
use gpui::{
    BorderStyle, Bounds, ContentMask, Corners, DevicePixels, Edges, Hsla, PlatformHeadlessRenderer,
    Point, Quad, Scene, Size,
};
use image::RgbaImage;

/// Channels may differ by this much from the expected value, so the assertions hold across
/// drivers without pinning exact rasterizer output.
const TOLERANCE: u8 = 3;

pub const RED: [u8; 4] = [255, 0, 0, 255];
pub const BLUE: [u8; 4] = [0, 0, 255, 255];
pub const WHITE: [u8; 4] = [255, 255, 255, 255];

type Draw = dyn FnMut(&Scene, Size<DevicePixels>) -> Result<RgbaImage>;

pub struct TestRenderer(Box<Draw>);

/// The renderer of this platform and the one of Linux. wgpu draws with Metal and Direct3D 12 too, so
/// its code is tested without a Linux machine.
pub fn renderers() -> Result<Vec<TestRenderer>> {
    Ok(vec![
        TestRenderer::new()?,
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        TestRenderer::headless(Box::new(gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?)),
    ])
}

impl TestRenderer {
    fn headless(mut renderer: Box<dyn PlatformHeadlessRenderer>) -> Self {
        Self(Box::new(move |scene, size| {
            renderer.render_scene_to_image(scene, size)
        }))
    }

    #[cfg(not(target_os = "windows"))]
    pub fn new() -> Result<Self> {
        use anyhow::Context as _;

        Ok(Self::headless(
            gpui_platform::current_headless_renderer()?
                .context("this platform has no headless renderer")?,
        ))
    }

    /// Direct3D 11 has no renderer without a window, so this one belongs to a window that is never
    /// shown.
    #[cfg(target_os = "windows")]
    pub fn new() -> Result<Self> {
        use gpui_renderer_d3d11::{D3D11Session, FontRenderingParams};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
        };
        use windows::core::w;

        // SAFETY: "STATIC" is a window class that every process has.
        let window = HiddenWindow(unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("bcui test"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                256,
                256,
                None,
                None,
                None,
                None,
            )?
        });
        let mut renderer = D3D11Session::new(true)?.create_renderer(
            window.0,
            FontRenderingParams {
                gamma_ratios: [0.; 4],
                grayscale_enhanced_contrast: 0.,
                subpixel_enhanced_contrast: 0.,
                is_bgr: false,
            },
        )?;
        Ok(Self(Box::new(move |scene, size| {
            // The window has to live as long as its renderer.
            let _window = &window;
            renderer.resize(size);
            renderer.render_to_image(scene, gpui::WindowBackgroundAppearance::Opaque)
        })))
    }

    pub fn render(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<RgbaImage> {
        (self.0)(scene, size)
    }
}

#[cfg(target_os = "windows")]
struct HiddenWindow(windows::Win32::Foundation::HWND);

#[cfg(target_os = "windows")]
impl Drop for HiddenWindow {
    fn drop(&mut self) {
        // SAFETY: The window was created by this thread and nothing else destroys it.
        unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0) }.ok();
    }
}

pub fn device_size(width: i32, height: i32) -> Size<DevicePixels> {
    Size {
        width: DevicePixels(width),
        height: DevicePixels(height),
    }
}

pub fn solid_quad(x: f32, y: f32, width: f32, height: f32, color: Hsla) -> Quad {
    let bounds = Bounds {
        origin: Point {
            x: x.into(),
            y: y.into(),
        },
        size: Size {
            width: width.into(),
            height: height.into(),
        },
    };
    Quad {
        order: 0,
        border_style: BorderStyle::Solid,
        bounds,
        content_mask: ContentMask { bounds },
        background: color.into(),
        border_color: color,
        corner_radii: Corners::default(),
        border_widths: Edges::default(),
    }
}

/// Red on the left half of a 128 by 64 image and blue on the right.
pub fn red_and_blue_scene() -> Scene {
    let mut scene = Scene::default();
    scene.insert_primitive(solid_quad(0., 0., 64., 64., gpui::red()));
    scene.insert_primitive(solid_quad(64., 0., 64., 64., gpui::blue()));
    scene
}

#[track_caller]
pub fn assert_color(actual: [u8; 4], expected: [u8; 4]) {
    assert!(
        colors_match(actual, expected),
        "pixel was {actual:?}, expected {expected:?}"
    );
}

pub fn colors_match(actual: [u8; 4], expected: [u8; 4]) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(actual, expected)| actual.abs_diff(expected) <= TOLERANCE)
}

pub fn rgba_pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    image.get_pixel(x, y).0
}

#[track_caller]
pub fn assert_pixel(image: &RgbaImage, x: u32, y: u32, expected: [u8; 4]) {
    let actual = rgba_pixel(image, x, y);
    assert!(
        colors_match(actual, expected),
        "pixel ({x}, {y}) was {actual:?}, expected {expected:?}"
    );
}
