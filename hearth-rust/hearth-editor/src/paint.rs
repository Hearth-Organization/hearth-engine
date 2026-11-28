//! Paints egui's output with wgpu (into the window, or into a picture for screenshots and tests).

#[allow(clippy::too_many_arguments)]
pub fn paint(
    r: &mut egui_wgpu::Renderer,
    ctx: &egui::Context,
    full: egui::FullOutput,
    size: [u32; 2],
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
) {
    let egui::FullOutput { shapes, mut textures_delta, pixels_per_point, .. } = full;
    let jobs = ctx.tessellate(shapes, pixels_per_point);
    for (id, deltas) in textures_delta.set.drain() {
        for delta in &deltas {
            r.update_texture(device, queue, id, delta);
        }
    }
    let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point };
    let extra = r.update_buffers(device, queue, encoder, &jobs, &screen);
    queue.submit(extra);
    {
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("editor interface"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        r.render(&mut pass, &jobs, &screen);
    }
    for id in textures_delta.free.drain() {
        r.free_texture(&id);
    }
}
