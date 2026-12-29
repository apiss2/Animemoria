struct View { canvas: vec2<f32>, image: vec2<f32>, crop: vec4<f32> }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smoothing: sampler;

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let scale = min(view.canvas.x / view.image.x, view.canvas.y / view.image.y);
    let shown = view.image * scale;
    let uv = (at.xy - (view.canvas - shown) / 2.0) / shown;
    let color = textureSampleLevel(picture, smoothing, uv, 0.0);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return vec4<f32>(0.0);
    }
    let low = view.crop.xy;
    let high = view.crop.xy + view.crop.zw;
    let edge = 2.0 / shown;
    let inside = all(uv >= low) && all(uv <= high);
    if (!inside) {
        return vec4<f32>(color.rgb * 0.35, 1.0);
    }
    if (any(uv < low + edge) || any(uv > high - edge)) {
        return vec4<f32>(1.0, 0.8, 0.1, 1.0);
    }
    return vec4<f32>(color.rgb, 1.0);
}
