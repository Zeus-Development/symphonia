// Symphonia
// Copyright (c) 2019-2026 The Project Symphonia Developers.
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! VIPER-PATCH(mkv-block-additions): a block group's BlockAdditions read by `MkvReader`, on WebM
//! files built here, well-formed and malformed: a malformed addition is ignored or refused, never
//! a panic.

use std::io::ErrorKind;

use symphonia_core::errors::Error;
use symphonia_core::formats::{FormatOptions, FormatReader};
use symphonia_core::io::{MediaSourceStream, MediaSourceStreamOptions, ReadOnlySource};

use crate::{BlockAddition, MkvReader};

/// An EBML element: its ID's bytes, its size as an 8-byte vint (or `size` when given), its body.
fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
    sized(id, body.len() as u64, body)
}

fn sized(id: &[u8], size: u64, body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&(size | (1 << 56)).to_be_bytes());
    out.extend_from_slice(body);
    out
}

fn uint(id: &[u8], value: u8) -> Vec<u8> {
    element(id, &[value])
}

/// A WebM file of one 16x8 VP9 track (AlphaMode `alpha_mode`, when given) and one cluster holding
/// `blocks`, each a SimpleBlock or BlockGroup element.
fn webm(alpha_mode: Option<u8>, blocks: &[Vec<u8>]) -> Vec<u8> {
    let header = element(&[0x1A, 0x45, 0xDF, 0xA3], &element(&[0x42, 0x82], b"webm"));
    let info = element(
        &[0x15, 0x49, 0xA9, 0x66],
        &[
            element(&[0x2A, 0xD7, 0xB1], &[0x0F, 0x42, 0x40]),
            element(&[0x4D, 0x80], b"test"),
            element(&[0x57, 0x41], b"test"),
        ]
        .concat(),
    );
    let mut video = [uint(&[0xB0], 16), uint(&[0xBA], 8)].concat();
    if let Some(mode) = alpha_mode {
        video.extend(uint(&[0x53, 0xC0], mode));
    }
    let entry = [
        uint(&[0xD7], 1),
        uint(&[0x73, 0xC5], 1),
        uint(&[0x83], 1),
        element(&[0x86], b"V_VP9"),
        element(&[0xE0], &video),
    ]
    .concat();
    let tracks = element(&[0x16, 0x54, 0xAE, 0x6B], &element(&[0xAE], &entry));
    let cluster =
        element(&[0x1F, 0x43, 0xB6, 0x75], &[uint(&[0xE7], 0), blocks.concat()].concat());
    let segment = element(&[0x18, 0x53, 0x80, 0x67], &[info, tracks, cluster].concat());
    [header, segment].concat()
}

/// A Block's body: track 1, relative time `at`, no lacing, then `frame`.
fn block(at: u8, frame: &[u8]) -> Vec<u8> {
    [&[0x81, 0x00, at, 0x00][..], frame].concat()
}

fn simple_block(at: u8, frame: &[u8]) -> Vec<u8> {
    element(&[0xA3], &block(at, frame))
}

/// A BlockGroup of `frame` and a BlockAdditions element whose body is `additions`.
fn group(at: u8, frame: &[u8], additions: &[u8]) -> Vec<u8> {
    let body = [element(&[0xA1], &block(at, frame)), element(&[0x75, 0xA1], additions)];
    element(&[0xA0], &body.concat())
}

fn more(body: &[Vec<u8>]) -> Vec<u8> {
    element(&[0xA6], &body.concat())
}

fn add_id(id: u8) -> Vec<u8> {
    uint(&[0xEE], id)
}

fn additional(data: &[u8]) -> Vec<u8> {
    element(&[0xA5], data)
}

fn reader(file: &[u8]) -> MkvReader<'static> {
    let source = Box::new(ReadOnlySource::new(std::io::Cursor::new(file.to_vec())));
    let stream = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
    MkvReader::try_new(stream, FormatOptions::default()).unwrap()
}

/// Each packet's data and the additions `block_additions` gives with it, until the end or an
/// error (its text).
fn packets(file: &[u8]) -> (Vec<(Vec<u8>, Vec<BlockAddition>)>, Option<String>) {
    let mut reader = reader(file);
    let mut out = Vec::new();
    loop {
        match reader.next_packet() {
            Ok(Some(packet)) => {
                out.push((packet.data.to_vec(), reader.block_additions().to_vec()))
            }
            Ok(None) => return (out, None),
            // A source of unknown length ends in an unexpected end of file.
            Err(Error::IoError(error)) if error.kind() == ErrorKind::UnexpectedEof => {
                return (out, None);
            }
            Err(error) => return (out, Some(error.to_string())),
        }
    }
}

fn addition(id: u64, data: &[u8]) -> BlockAddition {
    BlockAddition { id, data: data.into() }
}

#[test]
fn a_block_group_s_additions_follow_its_packet() {
    let file = webm(
        Some(1),
        &[
            group(0, b"key", &more(&[add_id(1), additional(b"alpha0")])),
            simple_block(1, b"plain"),
            group(
                2,
                b"inter",
                &[more(&[additional(b"alpha2")]), more(&[add_id(4), additional(b"x")])].concat(),
            ),
        ],
    );
    assert_eq!(reader(&file).alpha_mode(1), Some(1));
    assert_eq!(reader(&file).alpha_mode(2), None);
    assert!(reader(&file).block_additions().is_empty());
    let (read, error) = packets(&file);
    assert_eq!(error, None);
    assert_eq!(
        read,
        vec![
            (b"key".to_vec(), vec![addition(1, b"alpha0")]),
            (b"plain".to_vec(), vec![]),
            // A BlockMore with no BlockAddID is 1, the schema's default.
            (b"inter".to_vec(), vec![addition(1, b"alpha2"), addition(4, b"x")]),
        ]
    );
}

#[test]
fn a_track_with_no_alpha_mode_reads_0() {
    assert_eq!(reader(&webm(None, &[simple_block(0, b"f")])).alpha_mode(1), Some(0));
}

#[test]
fn a_block_more_without_its_additional_or_with_id_0_is_ignored() {
    let mores = [more(&[add_id(1)]), more(&[add_id(0), additional(b"zero")]), more(&[additional(b"a")])];
    let file = webm(Some(1), &[group(0, b"key", &mores.concat())]);
    assert_eq!(packets(&file), (vec![(b"key".to_vec(), vec![addition(1, b"a")])], None));
}

#[test]
fn a_truncated_block_more_is_ignored() {
    // The BlockMore states 40 bytes; its BlockAdditions holds 12.
    let cut = sized(&[0xA6], 40, &additional(b"ab"));
    let file = webm(Some(1), &[group(0, b"key", &cut), simple_block(1, b"next")]);
    let (read, error) = packets(&file);
    assert_eq!(error, None);
    assert_eq!(read, vec![(b"key".to_vec(), vec![]), (b"next".to_vec(), vec![])]);
}

#[test]
fn an_oversized_block_additional_is_ignored_without_its_allocation() {
    // The BlockAdditional states 2^40 bytes, past its BlockMore, so nothing is allocated for it.
    let huge = more(&[add_id(1), sized(&[0xA5], 1 << 40, b"abc")]);
    let file = webm(Some(1), &[group(0, b"key", &huge), simple_block(1, b"next")]);
    let (read, error) = packets(&file);
    assert_eq!(error, None);
    assert_eq!(read, vec![(b"key".to_vec(), vec![]), (b"next".to_vec(), vec![])]);
}

#[test]
fn a_file_cut_inside_an_addition_gives_no_packet() {
    let file = webm(Some(1), &[group(0, b"key", &more(&[add_id(1), additional(&[7; 64])]))]);
    let (read, _) = packets(&file[..file.len() - 20]);
    assert!(read.is_empty());
}
