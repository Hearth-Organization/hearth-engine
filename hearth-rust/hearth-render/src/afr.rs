//! Rendering on two graphics cards (alternate frame rendering, AFR): a renderer on each card, every mesh and picture
//! given to both, and the frames shared out in turn (frame 1 on the first card, frame 2 on the second...), so each
//! card has two frames' time for its picture. For recording and pictures drawn without a window (cinematics,
//! benchmarks, a server's thumbnails), and the window when a game asks for it. On a computer with one card, that
//! card draws every frame and nothing changes.

use crate::{MeshData, MeshId, Renderer, Scene, TextureId};

pub struct Afr {
    pub cards: Vec<Renderer>,
    frame: u64,
}

impl Afr {
    /// A renderer on each graphics card there is (two at most).
    pub fn new(width: u32, height: u32) -> Result<Afr, String> {
        let first = Renderer::headless(width, height)?;
        let mut cards = vec![first];
        if let Ok(second) = Renderer::headless_second_card(width, height) {
            if second.adapter_name != cards[0].adapter_name {
                cards.push(second);
            }
        }
        Ok(Afr { cards, frame: 0 })
    }

    /// The cards drawing, by name.
    pub fn names(&self) -> Vec<String> {
        self.cards.iter().map(|c| c.adapter_name.clone()).collect()
    }

    /// A mesh on every card (the same id on each).
    pub fn add_mesh(&mut self, mesh: &MeshData) -> Result<MeshId, String> {
        let mut id = None;
        for c in &mut self.cards {
            let got = c.add_mesh(mesh)?;
            if id.is_some_and(|i| i != got) {
                return Err("the graphics cards numbered a mesh differently".into());
            }
            id = Some(got);
        }
        id.ok_or_else(|| "no graphics card".into())
    }

    /// A picture on every card (the same id on each).
    pub fn add_texture(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<TextureId, String> {
        let mut id = None;
        for c in &mut self.cards {
            let got = c.add_texture(rgba, width, height)?;
            if id.is_some_and(|i| i != got) {
                return Err("the graphics cards numbered a picture differently".into());
            }
            id = Some(got);
        }
        id.ok_or_else(|| "no graphics card".into())
    }

    /// Which card draws the next frame.
    pub fn next_card(&self) -> usize {
        (self.frame % self.cards.len().max(1) as u64) as usize
    }

    /// Draws a frame on the card whose turn it is; gives the picture (RGBA) and which card drew it.
    pub fn render(&mut self, scene: &Scene) -> Result<(Vec<u8>, usize), String> {
        let k = self.next_card();
        self.frame += 1;
        let img = self.cards[k].render(scene)?;
        Ok((img, k))
    }
}
