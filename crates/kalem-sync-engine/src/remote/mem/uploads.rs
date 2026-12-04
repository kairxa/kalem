use super::*;

impl MemRemote {
    pub(super) fn upload_create(
        &mut self,
        key: &Key,
        cond: &Cond,
        size: u64,
        parts: u32,
        hash: [u8; 32],
    ) -> Result<Reply, Fault> {
        if parts < 2 || size == 0 {
            return Err(Fault::NoResend {
                status: 400,
                max: None,
            });
        }
        if let Some(max) = self.object_max
            && size > max
        {
            return Err(Fault::NoResend {
                status: 413,
                max: Some(max),
            });
        }
        if let Err(current) = self.model.check(key, cond) {
            return Ok(Reply::Precondition {
                current: self.current(current),
            });
        }
        self.uploads.retain(|_, open| open.key != *key);
        self.next_upload += 1;
        let upload = format!("u{}", self.next_upload);
        self.uploads.insert(
            upload.clone(),
            OpenUpload {
                key: key.clone(),
                cond: cond.clone(),
                size,
                parts,
                hash,
                received: BTreeMap::new(),
            },
        );
        Ok(Reply::UploadCreated {
            upload,
            part_size: self.part_size,
        })
    }

    pub(super) fn upload_part(
        &mut self,
        upload: &str,
        n: u32,
        body: &[u8],
        hash: [u8; 32],
    ) -> Result<Reply, Fault> {
        let open = self.uploads.get(upload).ok_or(Fault::UploadExpired)?;
        if n == 0 || n > open.parts {
            return Err(Fault::NoResend {
                status: 400,
                max: None,
            });
        }
        if self.mismatch_parts > 0 {
            self.mismatch_parts -= 1;
            return Err(Fault::HashMismatch);
        }
        if part_hash(body) != hash {
            return Err(Fault::HashMismatch);
        }
        self.uploads
            .get_mut(upload)
            .expect("an open upload stays open")
            .received
            .insert(n, body.to_vec());
        Ok(Reply::PartStored { n })
    }

    pub(super) fn upload_complete(&mut self, upload: &str) -> Result<Reply, Fault> {
        if let Some(key) = self.completed.get(upload).cloned() {
            return Ok(Reply::Precondition {
                current: self.current(self.model.current(&key)),
            });
        }
        let Some(open) = self.uploads.remove(upload) else {
            return Err(Fault::UploadExpired);
        };
        let whole = (1..=open.parts).all(|n| open.received.contains_key(&n));
        let mut bytes = Vec::new();
        let mut digests = Vec::new();
        if whole {
            for n in 1..=open.parts {
                let part = &open.received[&n];
                bytes.extend_from_slice(part);
                digests.push(part_hash(part));
            }
        }
        let verified =
            whole && bytes.len() as u64 == open.size && multipart_hash(&digests) == Some(open.hash);
        if !verified {
            let missing = !whole || bytes.len() as u64 != open.size;
            self.uploads.insert(upload.to_owned(), open);
            return Err(if missing {
                Fault::NoResend {
                    status: 400,
                    max: None,
                }
            } else {
                Fault::HashMismatch
            });
        }
        if let Err(current) = self.model.check(&open.key, &open.cond) {
            self.uploads.insert(upload.to_owned(), open);
            return Ok(Reply::Precondition {
                current: self.current(current),
            });
        }
        match self.commit(&open.key, &open.cond, bytes, Some((open.parts, open.hash))) {
            Ok(version) => {
                self.completed.insert(upload.to_owned(), open.key.clone());
                Ok(Reply::Stored {
                    receipt: self.receipt(&open.key),
                    version: Some(version),
                })
            }
            Err(current) => {
                self.uploads.insert(upload.to_owned(), open);
                Ok(Reply::Precondition {
                    current: self.current(current),
                })
            }
        }
    }

    pub(super) fn upload_abort(&mut self, upload: &str) -> Result<Reply, Fault> {
        if self.uploads.remove(upload).is_some() {
            Ok(Reply::Aborted)
        } else {
            Err(Fault::UploadExpired)
        }
    }
}
