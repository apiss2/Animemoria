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
    var low = view.crop.xy;
    var span = abs(view.crop.zw);
    let cut = view.crop.z < 0.0;
    var from_ = vec2<f32>(0.0);
    var part = vec2<f32>(1.0);
    if (cut) {
        from_ = low;
        part = span;
    }
    let size = view.image * part;
    let scale = min(view.canvas.x / size.x, view.canvas.y / size.y);
    let shown = size * scale;
    let place = (at.xy - (view.canvas - shown) / 2.0) / shown;
    let uv = from_ + place * part;
    let color = textureSampleLevel(picture, smoothing, uv, 0.0);
    if (any(place < vec2<f32>(0.0)) || any(place > vec2<f32>(1.0))) {
        return vec4<f32>(0.0);
    }
    if (cut || view.crop.z == 0.0) {
        return vec4<f32>(color.rgb, 1.0);
    }
    let high = low + span;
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
