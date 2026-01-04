use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec4};

#[derive(Clone)]
pub struct Mesh {
    pub vertex_buffer: Vec<Vertex>,
    pub index_buffer: Vec<u16>,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct Vertex {
    pub position: Vec4,
    pub color: Vec4,
}

pub struct Quad;

impl Quad {
    pub fn new() -> Mesh {
        let vertex_data = [
            Vertex {
                position: Vec4::new(-0.5, -0.5, 0.0, 1.0),
                color: Vec4::new(1.0, 0.0, 0.0, 1.0),
            },
            Vertex {
                position: Vec4::new(0.5, -0.5, 0.0, 1.0),
                color: Vec4::new(0.0, 1.0, 0.0, 1.0),
            },
            Vertex {
                position: Vec4::new(0.5, 0.5, 0.0, 1.0),
                color: Vec4::new(0.0, 0.0, 1.0, 1.0),
            },
            Vertex {
                position: Vec4::new(-0.5, 0.5, 0.0, 1.0),
                color: Vec4::new(1.0, 1.0, 0.0, 1.0),
            },
        ];

        let index_data: [u16; 6] = [0, 1, 2, 2, 3, 0];

        Mesh {
            vertex_buffer: vertex_data.to_vec(),
            index_buffer: index_data.to_vec(),
        }
    }
}
