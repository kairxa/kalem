use crate::local::{ApplyBatch, ApplyOp, Expect};
use crate::model::B3;

#[derive(Clone)]
pub struct BatchView {
    pub copies: Vec<(String, Vec<u8>)>,
    pub renames: Vec<(String, String)>,
    pub removes: Vec<(String, B3, String)>,
    pub writes: Vec<(String, Vec<u8>, Option<B3>)>,
    pub order: Vec<char>,
}

#[must_use]
pub fn view_batch(batch: &ApplyBatch) -> BatchView {
    let mut view = BatchView {
        copies: Vec::new(),
        renames: Vec::new(),
        removes: Vec::new(),
        writes: Vec::new(),
        order: Vec::new(),
    };
    for op in &batch.ops {
        match op {
            ApplyOp::Copy {
                original, bytes, ..
            } => {
                view.copies.push((original.clone(), bytes.bytes().to_vec()));
                view.order.push('C');
            }
            ApplyOp::Rename { from, to, .. } => {
                view.renames.push((from.clone(), to.clone()));
                view.order.push('R');
            }
            ApplyOp::Remove {
                path,
                expect,
                proof,
            } => {
                view.removes
                    .push((path.clone(), *expect, proof.key().as_str().to_owned()));
                view.order.push('D');
            }
            ApplyOp::Write {
                path,
                bytes,
                expect,
            } => {
                let expect = match expect {
                    Expect::Absent => None,
                    Expect::Is(hash) => Some(*hash),
                };
                view.writes
                    .push((path.clone(), bytes.bytes().to_vec(), expect));
                view.order.push('W');
            }
        }
    }
    view
}
