use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use tine_engine::Content;
use tine_ops::assets::{
    self, AssetAccessError, ASSET_INGRESS_MAX_BYTES, MAX_PHOTO_BYTES, MAX_RECORDING_BYTES,
};
use tine_store::{Store, StoreError};

fn boundary_file(path: &Path, len: u64) -> File {
    let mut file = OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    file.write_all(&[3]).unwrap();
    file.seek(SeekFrom::Start(len - 1)).unwrap();
    file.write_all(&[7]).unwrap();
    file
}

#[test]
fn bounded_asset_read_admits_through_ingress_limit() {
    let _integration_guard = crate::integration_lock();
    let graph = tempfile::tempdir().unwrap();
    let assets_dir = graph.path().join("assets");
    std::fs::create_dir(&assets_dir).unwrap();
    let (store, _, _) = Store::open(graph.path(), Default::default()).unwrap();
    let limit = ASSET_INGRESS_MAX_BYTES as u64;

    for len in [limit - 1, limit, limit + 1] {
        let name = format!("ingress-{len}.png");
        drop(boundary_file(&assets_dir.join(&name), len));
        let outcome = assets::read_asset(&store, &name, limit);
        if len <= limit {
            let bytes = outcome.unwrap();
            assert_eq!(bytes.len() as u64, len);
            assert_eq!((bytes[0], bytes[bytes.len() - 1]), (3, 7));
        } else {
            match outcome.unwrap_err() {
                AssetAccessError::Store(StoreError::TooLarge {
                    limit: cap,
                    len: actual,
                }) => {
                    assert_eq!((cap, actual), (limit, len));
                }
                other => panic!("expected a size refusal, got {other:?}"),
            }
        }
    }
}

#[test]
fn stream_import_commits_through_each_capture_limit() {
    let _integration_guard = crate::integration_lock();
    let graph = tempfile::tempdir().unwrap();
    let (store, _, _) = Store::open(graph.path(), Default::default()).unwrap();
    let input = tempfile::tempdir().unwrap();

    for (ext, limit) in [("jpg", MAX_PHOTO_BYTES), ("m4a", MAX_RECORDING_BYTES)] {
        for len in [limit - 1, limit, limit + 1] {
            let name = format!("capture-{len}.{ext}");
            let source = boundary_file(&input.path().join(&name), len);
            let result = assets::import_asset_file(
                &store,
                &name,
                Content::Stream {
                    source,
                    max_bytes: limit,
                },
            );
            let path = graph.path().join("assets").join(&name);
            if len <= limit {
                assert_eq!(result.unwrap(), name);
                let mut saved = File::open(path).unwrap();
                assert_eq!(saved.metadata().unwrap().len(), len);
                let mut endpoints = [0; 2];
                saved.read_exact(&mut endpoints[..1]).unwrap();
                saved.seek(SeekFrom::End(-1)).unwrap();
                saved.read_exact(&mut endpoints[1..]).unwrap();
                assert_eq!(endpoints, [3, 7]);
            } else {
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
                assert!(!path.try_exists().unwrap());
            }
        }
    }
}
