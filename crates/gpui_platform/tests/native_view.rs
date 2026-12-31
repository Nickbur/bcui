// Added to bcui by Mykola Burakov; not part of GPUI.

//! The hole that a native view, which the system composites beneath the window's content, shows
//! through.

#![cfg(any(target_os = "macos", target_os = "windows"))]

mod support;

use anyhow::Result;
use gpui::{HitboxId, NativeViewId, PaintNativeView, Quad};
use support::{
    BLUE, RED, TestRenderer, WHITE, assert_pixel, device_size, red_and_blue_scene, solid_quad,
};

const NOTHING: [u8; 4] = [0, 0, 0, 0];

#[test]
fn a_native_view_erases_what_was_painted_before_it_and_not_after() -> Result<()> {
    let mut renderer = TestRenderer::new()?;
    let mut scene = red_and_blue_scene();
    scene.insert_primitive(native_view(16., 8., 96., 48.));
    scene.insert_primitive(solid_quad(60., 28., 8., 8., gpui::white()));
    scene.finish();
    let image = renderer.render(&scene, device_size(128, 64))?;

    assert_pixel(&image, 15, 32, RED);
    assert_pixel(&image, 16, 32, NOTHING);
    assert_pixel(&image, 111, 32, NOTHING);
    assert_pixel(&image, 112, 32, BLUE);
    assert_pixel(&image, 64, 7, BLUE);
    assert_pixel(&image, 64, 8, NOTHING);
    assert_pixel(&image, 64, 32, WHITE);
    Ok(())
}

#[test]
fn a_clipped_native_view_erases_only_the_part_it_shows() -> Result<()> {
    let mut renderer = TestRenderer::new()?;
    let mut scene = red_and_blue_scene();
    let mut view = native_view(16., 8., 96., 48.);
    view.content_mask = solid_quad(0., 0., 40., 64., gpui::black()).content_mask;
    scene.insert_primitive(view);
    scene.finish();
    let image = renderer.render(&scene, device_size(128, 64))?;

    assert_pixel(&image, 39, 32, NOTHING);
    assert_pixel(&image, 40, 32, RED);
    assert_pixel(&image, 100, 32, BLUE);
    Ok(())
}

fn native_view(x: f32, y: f32, width: f32, height: f32) -> PaintNativeView {
    let Quad {
        bounds,
        content_mask,
        ..
    } = solid_quad(x, y, width, height, gpui::black());
    PaintNativeView {
        order: 0,
        id: NativeViewId::for_test(1),
        hitbox_id: HitboxId::placeholder(),
        bounds,
        content_mask,
        background: gpui::transparent_black(),
    }
}
