// Added to bcui from pull request 999 of zed-industries/gpui.

//! Backdrop blurs, as each renderer that runs on this platform draws them.

#![cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]

mod support;

use anyhow::Result;
use gpui::{BackdropBlur, Corners, Quad, ScaledPixels, Scene};
use support::{
    BLUE, RED, WHITE, assert_color, assert_pixel, device_size, red_and_blue_scene, renderers,
    rgba_pixel, solid_quad,
};

#[test]
fn backdrop_blurs_mix_what_is_behind_them_within_their_bounds() -> Result<()> {
    for mut renderer in renderers()? {
        // Each sigma shrinks the backdrop by a different factor before blurring it.
        for sigma in [2., 6., 24.] {
            let mut scene = red_and_blue_scene();
            scene.insert_primitive(backdrop_blur(16., 8., 96., 48., sigma));
            scene.finish();
            let image = renderer.render(&scene, device_size(128, 64))?;

            // Above the bounds, the edge between red and blue stays sharp.
            assert_pixel(&image, 63, 4, RED);
            assert_pixel(&image, 64, 4, BLUE);
            // Within them, it is a gradient that is symmetric about the edge.
            let left = rgba_pixel(&image, 63, 32);
            let right = rgba_pixel(&image, 64, 32);
            assert!(
                (128..=190).contains(&left[0]) && (65..=127).contains(&left[2]),
                "sigma {sigma}: left of the edge was {left:?}"
            );
            assert_color(right, [left[2], 0, left[0], 255]);
        }
    }
    Ok(())
}

#[test]
fn backdrop_blurs_do_not_affect_what_is_drawn_after_them() -> Result<()> {
    for mut renderer in renderers()? {
        let mut scene = red_and_blue_scene();
        scene.insert_primitive(backdrop_blur(16., 8., 96., 48., 6.));
        scene.finish();
        let without_quads = renderer.render(&scene, device_size(128, 64))?;

        // One opaque quad over the blur, and one beside it that the blur would
        // read if it were drawn first.
        let mut scene = red_and_blue_scene();
        scene.insert_primitive(backdrop_blur(16., 8., 96., 48., 6.));
        scene.insert_primitive(solid_quad(60., 28., 8., 8., gpui::white()));
        scene.insert_primitive(solid_quad(0., 58., 128., 6., gpui::white()));
        scene.finish();
        let image = renderer.render(&scene, device_size(128, 64))?;

        assert_pixel(&image, 60, 28, WHITE);
        assert_pixel(&image, 67, 35, WHITE);
        assert_pixel(&image, 64, 60, WHITE);
        for (x, y) in [(58, 32), (69, 32), (64, 40), (64, 55), (20, 55)] {
            assert_pixel(&image, x, y, rgba_pixel(&without_quads, x, y));
        }
    }
    Ok(())
}

#[test]
fn backdrop_blurs_read_what_is_beside_their_bounds() -> Result<()> {
    for mut renderer in renderers()? {
        let mut scene = Scene::default();
        scene.insert_primitive(solid_quad(0., 0., 64., 64., gpui::blue()));
        scene.insert_primitive(solid_quad(0., 0., 30., 64., gpui::red()));
        scene.insert_primitive(backdrop_blur(32., 0., 32., 64., 6.));
        scene.finish();
        let image = renderer.render(&scene, device_size(64, 64))?;
        assert_pixel(&image, 29, 32, RED);
        assert_pixel(&image, 31, 32, BLUE);
        let [red, _, blue, _] = rgba_pixel(&image, 32, 32);
        assert!(
            red > 60 && blue > 100,
            "the blur missed the red quad: {:?}",
            rgba_pixel(&image, 32, 32)
        );
        assert_pixel(&image, 60, 32, BLUE);
    }
    Ok(())
}

#[test]
fn backdrop_blurs_are_clipped_rounded_and_faded() -> Result<()> {
    for mut renderer in renderers()? {
        let mut render = |blur: BackdropBlur| {
            let mut scene = red_and_blue_scene();
            scene.insert_primitive(blur);
            scene.finish();
            renderer.render(&scene, device_size(128, 64))
        };
        let blur = backdrop_blur(56., 8., 16., 48., 8.);
        let full = render(blur)?;
        let [full_red, _, full_blue, _] = rgba_pixel(&full, 57, 9);
        assert!(
            full_red < 240 && full_blue > 15,
            "the corner wasn't blurred"
        );

        let rounded = render(BackdropBlur {
            corner_radii: Corners::all(ScaledPixels::from(8.)),
            ..blur
        })?;
        assert_pixel(&rounded, 56, 8, RED);
        assert_pixel(&rounded, 71, 8, BLUE);
        assert_pixel(&rounded, 71, 55, BLUE);
        assert_pixel(&rounded, 56, 55, RED);
        assert_pixel(&rounded, 63, 32, rgba_pixel(&full, 63, 32));

        let mut clipped = blur;
        clipped.content_mask.bounds.size.height = ScaledPixels::from(16.);
        let clipped = render(clipped)?;
        assert_pixel(&clipped, 63, 20, rgba_pixel(&full, 63, 20));
        assert_pixel(&clipped, 63, 26, RED);

        let faded = render(BackdropBlur {
            opacity: 0.5,
            ..blur
        })?;
        let [red, _, blue, _] = rgba_pixel(&full, 63, 32);
        let halfway = [
            ((u16::from(red) + 255) / 2) as u8,
            0,
            (u16::from(blue) / 2) as u8,
            255,
        ];
        assert_pixel(&faded, 63, 32, halfway);
    }
    Ok(())
}

#[test]
fn hidden_backdrop_blurs_change_nothing() -> Result<()> {
    for mut renderer in renderers()? {
        let mut scene = red_and_blue_scene();
        scene.insert_primitive(backdrop_blur(300., 8., 96., 48., 6.));
        scene.insert_primitive(solid_quad(60., 28., 8., 8., gpui::white()));
        scene.finish();
        let image = renderer.render(&scene, device_size(128, 64))?;
        assert_pixel(&image, 58, 32, RED);
        assert_pixel(&image, 69, 32, BLUE);
        assert_pixel(&image, 64, 32, WHITE);
    }
    Ok(())
}

#[test]
fn a_backdrop_blur_includes_the_blur_below_it() -> Result<()> {
    for mut renderer in renderers()? {
        let mut render = |blurs: &[BackdropBlur]| {
            let mut scene = red_and_blue_scene();
            for blur in blurs {
                scene.insert_primitive(*blur);
            }
            scene.finish();
            renderer.render(&scene, device_size(128, 64))
        };
        let blur = backdrop_blur(16., 8., 96., 48., 6.);
        let once = render(&[blur])?;
        let twice = render(&[blur, blur])?;
        // Blurring again widens the gradient, so it reaches further into the red.
        let (once, twice) = (rgba_pixel(&once, 55, 32), rgba_pixel(&twice, 55, 32));
        assert!(
            twice[2] > once[2] + 10,
            "one blur gave {once:?}, two gave {twice:?}"
        );
    }
    Ok(())
}

fn backdrop_blur(x: f32, y: f32, width: f32, height: f32, sigma: f32) -> BackdropBlur {
    let Quad {
        bounds,
        content_mask,
        ..
    } = solid_quad(x, y, width, height, gpui::black());
    BackdropBlur {
        order: 0,
        sigma: ScaledPixels::from(sigma),
        bounds,
        content_mask,
        corner_radii: Corners::default(),
        opacity: 1.,
        pad: 0,
    }
}
