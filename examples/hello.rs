use hotn::prelude::*;

fn main() -> Result<(), String> {
    hotn::app::run(
        "Hello",
        // Once, at the start: two textures, a grey chessboard and plain red.
        |gfx| gfx.load_textures(&[texture::checker([210; 3], [90; 3], 8), texture::plain([230, 60, 50])]),
        // Then for every frame.
        |tiles, cx| {
            let red = *tiles + 1;
            cx.look(&Camera::new(vec3(0.0, 2.0, 5.0), vec3(0.0, 0.5, 0.0)));
            cx.frame.lamp(vec3(cx.time.cos() * 2.0, 2.0, cx.time.sin() * 2.0), 7.0, vec3(2.0, 1.1, 0.4));

            let mut shapes = cx.frame.shapes(Light::night());
            shapes.block(vec3(0.0, -0.1, 0.0), vec3(10.0, 0.2, 10.0), *tiles, Vec3::ONE);
            shapes.cube(&Mat4::from_rotation_y(cx.time), vec3(0.0, 0.6, 0.0), Vec3::ONE, red, Vec3::ONE);

            cx.ui().center(12.0, 2.0, [1.0, 0.8, 0.4, 1.0], "hello");
        },
    )
}
