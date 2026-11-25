/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! GL_OES_matrix_palette, which OpenGL 2.1 lacks: skinned vertices and
//! normals are worked out on the CPU at draw time, in eye space.

use super::gl21;
use super::gl21::types::*;
use super::gles11;
use crate::gles::util::fixed_to_float;

/// As iPhones with a PowerVR SGX report.
pub const MAX_PALETTE_MATRICES: usize = 11;
pub const MAX_VERTEX_UNITS: GLint = 4;

/// The matrix index or weight array.
#[derive(Clone, Copy)]
pub struct Array {
    pub enabled: bool,
    pub size: GLint,
    pub type_: GLenum,
    pub stride: GLsizei,
    /// An offset if `buffer_binding` isn't 0.
    pub pointer: *const GLvoid,
    pub buffer_binding: GLuint,
}
impl Array {
    fn new(type_: GLenum) -> Self {
        Array {
            enabled: false,
            size: 0,
            type_,
            stride: 0,
            pointer: std::ptr::null(),
            buffer_binding: 0,
        }
    }
}

pub struct MatrixPalette {
    /// The matrix mode is MATRIX_PALETTE_OES. OpenGL keeps the mode set
    /// before it.
    pub mode: bool,
    pub enabled: bool,
    pub current: usize,
    pub matrices: [[GLfloat; 16]; MAX_PALETTE_MATRICES],
    pub indices: Array,
    pub weights: Array,
    positions: Vec<GLfloat>,
    normals: Vec<GLfloat>,
}
impl Default for MatrixPalette {
    fn default() -> Self {
        let mut identity = [0.0; 16];
        for i in 0..4 {
            identity[i * 5] = 1.0;
        }
        MatrixPalette {
            mode: false,
            enabled: false,
            current: 0,
            matrices: [identity; MAX_PALETTE_MATRICES],
            indices: Array::new(gl21::UNSIGNED_BYTE),
            weights: Array::new(gl21::FLOAT),
            positions: Vec::new(),
            normals: Vec::new(),
        }
    }
}

/// What [MatrixPalette::begin_skinning] changed, for
/// [MatrixPalette::end_skinning] to put back.
pub struct SkinningBackup {
    vertex: ClientArray,
    normal: Option<(ClientArray, bool)>,
    array_buffer: GLint,
    matrix_mode: GLint,
}

/// An array as OpenGL has it, read back with glGet.
struct ClientArray {
    size: GLint,
    type_: GLenum,
    stride: GLsizei,
    pointer: *const GLvoid,
    buffer_binding: GLuint,
}
impl ClientArray {
    unsafe fn get(
        size: Option<GLenum>,
        type_: GLenum,
        stride: GLenum,
        pointer: GLenum,
        binding: GLenum,
    ) -> Self {
        let get = |pname| {
            let mut value = 0;
            gl21::GetIntegerv(pname, &mut value);
            value
        };
        let mut ptr: *mut GLvoid = std::ptr::null_mut();
        // gl_generator gives glGetPointerv the wrong signature, see
        // https://github.com/brendanzab/gl-rs/issues/541
        #[allow(clippy::unnecessary_mut_passed)]
        gl21::GetPointerv(pointer, &mut ptr);
        ClientArray {
            size: size.map_or(3, get),
            type_: get(type_) as GLenum,
            stride: get(stride),
            pointer: ptr.cast_const(),
            buffer_binding: get(binding) as GLuint,
        }
    }
    fn from_array(array: &Array) -> Self {
        ClientArray {
            size: array.size,
            type_: array.type_,
            stride: array.stride,
            pointer: array.pointer,
            buffer_binding: array.buffer_binding,
        }
    }

    /// Each vertex's components, as floats, padded with (0, 0, 0, 1). With
    /// `normalized`, signed integers map to [-1, 1], as for normals.
    unsafe fn read(&self, vertices: &[usize], normalized: bool) -> Vec<[GLfloat; 4]> {
        let element_size = match self.type_ {
            gl21::FLOAT | gles11::FIXED | gl21::INT => 4,
            gl21::SHORT => 2,
            gl21::BYTE | gl21::UNSIGNED_BYTE => 1,
            _ => unimplemented!("array type {:#x}", self.type_),
        };
        let mut old_binding = 0;
        let base: *const u8 = if self.buffer_binding != 0 {
            gl21::GetIntegerv(gl21::ARRAY_BUFFER_BINDING, &mut old_binding);
            gl21::BindBuffer(gl21::ARRAY_BUFFER, self.buffer_binding);
            let mapped = gl21::MapBuffer(gl21::ARRAY_BUFFER, gl21::READ_ONLY);
            assert!(!mapped.is_null());
            mapped.cast::<u8>().add(self.pointer as usize)
        } else {
            assert!(!self.pointer.is_null(), "No array pointer");
            self.pointer.cast()
        };
        let size = self.size as usize;
        let stride = if self.stride == 0 {
            size * element_size
        } else {
            self.stride as usize
        };
        let result = vertices
            .iter()
            .map(|&vertex| {
                let mut out = [0.0, 0.0, 0.0, 1.0];
                for (i, out) in out.iter_mut().enumerate().take(size) {
                    let ptr = base.add(vertex * stride + i * element_size);
                    *out = match self.type_ {
                        gl21::FLOAT => ptr.cast::<GLfloat>().read_unaligned(),
                        gles11::FIXED => fixed_to_float(ptr.cast::<GLfixed>().read_unaligned()),
                        gl21::INT => ptr.cast::<GLint>().read_unaligned() as GLfloat,
                        gl21::SHORT => {
                            let c = ptr.cast::<GLshort>().read_unaligned() as GLfloat;
                            if normalized {
                                (2.0 * c + 1.0) / 65535.0
                            } else {
                                c
                            }
                        }
                        gl21::BYTE => {
                            let c = ptr.cast::<GLbyte>().read_unaligned() as GLfloat;
                            if normalized {
                                (2.0 * c + 1.0) / 255.0
                            } else {
                                c
                            }
                        }
                        _ => ptr.read() as GLfloat,
                    };
                }
                out
            })
            .collect();
        if self.buffer_binding != 0 {
            gl21::UnmapBuffer(gl21::ARRAY_BUFFER);
            gl21::BindBuffer(gl21::ARRAY_BUFFER, old_binding as GLuint);
        }
        result
    }

    unsafe fn restore_vertex(&self) {
        gl21::BindBuffer(gl21::ARRAY_BUFFER, self.buffer_binding);
        gl21::VertexPointer(self.size, self.type_, self.stride, self.pointer);
    }
    unsafe fn restore_normal(&self) {
        gl21::BindBuffer(gl21::ARRAY_BUFFER, self.buffer_binding);
        gl21::NormalPointer(self.type_, self.stride, self.pointer);
    }
}

impl MatrixPalette {
    /// The extension's glGet parameters.
    pub fn param(&self, pname: GLenum) -> Option<GLint> {
        let array = |array: &Array, which| match which {
            0 => array.enabled.into(),
            1 => array.size,
            2 => array.type_ as GLint,
            3 => array.stride,
            _ => array.buffer_binding as GLint,
        };
        Some(match pname {
            gl21::MATRIX_MODE if self.mode => gles11::MATRIX_PALETTE_OES as GLint,
            gles11::MATRIX_PALETTE_OES => self.enabled.into(),
            gles11::MAX_PALETTE_MATRICES_OES => MAX_PALETTE_MATRICES as GLint,
            gles11::MAX_VERTEX_UNITS_OES => MAX_VERTEX_UNITS,
            gles11::CURRENT_PALETTE_MATRIX_OES => self.current as GLint,
            gles11::MATRIX_INDEX_ARRAY_OES => array(&self.indices, 0),
            gles11::MATRIX_INDEX_ARRAY_SIZE_OES => array(&self.indices, 1),
            gles11::MATRIX_INDEX_ARRAY_TYPE_OES => array(&self.indices, 2),
            gles11::MATRIX_INDEX_ARRAY_STRIDE_OES => array(&self.indices, 3),
            gles11::MATRIX_INDEX_ARRAY_BUFFER_BINDING_OES => array(&self.indices, 4),
            gles11::WEIGHT_ARRAY_OES => array(&self.weights, 0),
            gles11::WEIGHT_ARRAY_SIZE_OES => array(&self.weights, 1),
            gles11::WEIGHT_ARRAY_TYPE_OES => array(&self.weights, 2),
            gles11::WEIGHT_ARRAY_STRIDE_OES => array(&self.weights, 3),
            gles11::WEIGHT_ARRAY_BUFFER_BINDING_OES => array(&self.weights, 4),
            _ => return None,
        })
    }

    /// Runs a matrix operation. In palette mode it applies to the current
    /// palette matrix, using OpenGL's modelview stack for the maths.
    pub unsafe fn matrix_op(&mut self, op: impl FnOnce()) {
        if !self.mode {
            op();
            return;
        }
        let matrix = &mut self.matrices[self.current];
        let mut old_mode = 0;
        gl21::GetIntegerv(gl21::MATRIX_MODE, &mut old_mode);
        gl21::MatrixMode(gl21::MODELVIEW);
        gl21::PushMatrix();
        gl21::LoadMatrixf(matrix.as_ptr());
        op();
        gl21::GetFloatv(gl21::MODELVIEW_MATRIX, matrix.as_mut_ptr());
        gl21::PopMatrix();
        gl21::MatrixMode(old_mode as GLenum);
    }

    pub unsafe fn load_from_modelview(&mut self) {
        let matrix = &mut self.matrices[self.current];
        gl21::GetFloatv(gl21::MODELVIEW_MATRIX, matrix.as_mut_ptr());
    }

    /// If the palette is on, skins `vertices` (the indices drawn) into eye
    /// space on the CPU, and draws them with an identity modelview matrix.
    /// Normals are skinned too when lighting is on.
    pub unsafe fn begin_skinning(&mut self, vertices: &[usize]) -> Option<SkinningBackup> {
        if !self.enabled {
            return None;
        }
        if !self.indices.enabled || !self.weights.enabled {
            log!("TODO: matrix palette without its index and weight arrays");
            return None;
        }
        let last = *vertices.iter().max()?;

        let vertex = ClientArray::get(
            Some(gl21::VERTEX_ARRAY_SIZE),
            gl21::VERTEX_ARRAY_TYPE,
            gl21::VERTEX_ARRAY_STRIDE,
            gl21::VERTEX_ARRAY_POINTER,
            gl21::VERTEX_ARRAY_BUFFER_BINDING,
        );
        let positions = vertex.read(vertices, false);
        let normal_enabled = gl21::IsEnabled(gl21::NORMAL_ARRAY) == gl21::TRUE;
        let normal = ClientArray::get(
            None,
            gl21::NORMAL_ARRAY_TYPE,
            gl21::NORMAL_ARRAY_STRIDE,
            gl21::NORMAL_ARRAY_POINTER,
            gl21::NORMAL_ARRAY_BUFFER_BINDING,
        );
        let normals = if gl21::IsEnabled(gl21::LIGHTING) != gl21::TRUE {
            None
        } else if normal_enabled {
            Some(normal.read(vertices, true))
        } else {
            let mut current = [0.0; 4];
            gl21::GetFloatv(gl21::CURRENT_NORMAL, current.as_mut_ptr());
            Some(vec![current; vertices.len()])
        };
        let indices = ClientArray::from_array(&self.indices).read(vertices, false);
        let weights = ClientArray::from_array(&self.weights).read(vertices, false);
        let units = self.indices.size.min(self.weights.size) as usize;
        let rescale = gl21::IsEnabled(gl21::RESCALE_NORMAL) == gl21::TRUE;
        let normal_matrices = self.matrices.map(|m| inverse_transpose_3x3(&m));

        self.positions.clear();
        self.positions.resize((last + 1) * 4, 0.0);
        self.normals.clear();
        self.normals.resize((last + 1) * 3, 0.0);
        for (k, &vertex) in vertices.iter().enumerate() {
            let p = positions[k];
            let mut position = [0.0; 4];
            let mut normal = [0.0; 3];
            for j in 0..units {
                let index = indices[k][j] as usize;
                let weight = weights[k][j];
                if index >= MAX_PALETTE_MATRICES {
                    continue;
                }
                let m = &self.matrices[index];
                for (r, out) in position.iter_mut().enumerate() {
                    *out += weight
                        * (m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r] * p[3]);
                }
                if let Some(normals) = &normals {
                    let n = normals[k];
                    let it = &normal_matrices[index];
                    for (r, out) in normal.iter_mut().enumerate() {
                        *out += weight * (it[r][0] * n[0] + it[r][1] * n[1] + it[r][2] * n[2]);
                    }
                }
            }
            // With an identity modelview matrix, rescaling does nothing.
            if rescale {
                let length = normal.iter().map(|c| c * c).sum::<GLfloat>().sqrt();
                if length != 0.0 {
                    normal.iter_mut().for_each(|c| *c /= length);
                }
            }
            self.positions[vertex * 4..][..4].copy_from_slice(&position);
            self.normals[vertex * 3..][..3].copy_from_slice(&normal);
        }

        let mut array_buffer = 0;
        gl21::GetIntegerv(gl21::ARRAY_BUFFER_BINDING, &mut array_buffer);
        let mut matrix_mode = 0;
        gl21::GetIntegerv(gl21::MATRIX_MODE, &mut matrix_mode);
        gl21::BindBuffer(gl21::ARRAY_BUFFER, 0);
        gl21::VertexPointer(4, gl21::FLOAT, 0, self.positions.as_ptr().cast());
        let normal = normals.map(|_| {
            gl21::NormalPointer(gl21::FLOAT, 0, self.normals.as_ptr().cast());
            gl21::EnableClientState(gl21::NORMAL_ARRAY);
            (normal, normal_enabled)
        });
        gl21::MatrixMode(gl21::MODELVIEW);
        gl21::PushMatrix();
        gl21::LoadIdentity();
        Some(SkinningBackup {
            vertex,
            normal,
            array_buffer,
            matrix_mode,
        })
    }

    pub unsafe fn end_skinning(&mut self, backup: Option<SkinningBackup>) {
        let Some(backup) = backup else {
            return;
        };
        gl21::PopMatrix();
        gl21::MatrixMode(backup.matrix_mode as GLenum);
        backup.vertex.restore_vertex();
        if let Some((normal, enabled)) = backup.normal {
            normal.restore_normal();
            if !enabled {
                gl21::DisableClientState(gl21::NORMAL_ARRAY);
            }
        }
        gl21::BindBuffer(gl21::ARRAY_BUFFER, backup.array_buffer as GLuint);
    }
}

/// The inverse transpose of a column-major matrix's upper-left 3x3, as
/// rows, which turns normals. A singular matrix gives zeros.
fn inverse_transpose_3x3(m: &[GLfloat; 16]) -> [[GLfloat; 3]; 3] {
    let a = |r: usize, c: usize| m[c * 4 + r];
    // Cofactors, which are the inverse's transpose times the determinant.
    let mut cof = [[0.0; 3]; 3];
    for (r, row) in cof.iter_mut().enumerate() {
        for (c, out) in row.iter_mut().enumerate() {
            let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
            let (c1, c2) = ((c + 1) % 3, (c + 2) % 3);
            *out = a(r1, c1) * a(r2, c2) - a(r1, c2) * a(r2, c1);
        }
    }
    let det = a(0, 0) * cof[0][0] + a(0, 1) * cof[0][1] + a(0, 2) * cof[0][2];
    if det == 0.0 {
        return [[0.0; 3]; 3];
    }
    cof.map(|row| row.map(|c| c / det))
}
