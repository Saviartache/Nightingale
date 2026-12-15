fn atom(kind: &[u8; 4], fields: &[u32], payload: &[u8]) -> Vec<u8> {
    let size = (8 + std::mem::size_of_val(fields) + payload.len()) as u32;
    let mut bytes = size.to_be_bytes().to_vec();
    bytes.extend(kind);
    bytes.extend(fields.iter().flat_map(|word| word.to_be_bytes()));
    bytes.extend(payload);
    bytes
}

pub(crate) fn initialization() -> Vec<u8> {
    // ES, decoder config, AAC-LC AudioSpecificConfig (44.1 kHz stereo), SL config.
    let descriptors = [
        3, 25, 0, 1, 0, 4, 17, 0x40, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 2, 0x12, 0x10, 6, 1,
        2,
    ];
    let esds = atom(b"esds", &[0], &descriptors);
    let mp4a = atom(b"mp4a", &[0, 1, 0, 0, 0x20010, 0, 44100 << 16], &esds);
    let tables = [
        atom(b"stsd", &[0, 1], &mp4a),
        atom(b"stts", &[0, 0], &[]),
        atom(b"stsc", &[0, 0], &[]),
        atom(b"stsz", &[0, 0, 0], &[]),
        atom(b"stco", &[0, 0], &[]),
    ];
    let mdia = [
        atom(b"mdhd", &[0, 0, 0, 44100, 0, 0x55c40000], &[]),
        atom(
            b"hdlr",
            &[0, 0, u32::from_be_bytes(*b"soun"), 0, 0, 0],
            &[0],
        ),
        atom(b"minf", &[], &atom(b"stbl", &[], &tables.concat())),
    ];
    let mut track = [0; 21];
    track[3] = 1;
    let trak = [
        atom(b"tkhd", &track, &[]),
        atom(b"mdia", &[], &mdia.concat()),
    ];
    let trex = atom(b"trex", &[0, 1, 1, 1024, 6, 0], &[]);
    let mut movie = [0; 25];
    movie[3] = 44100;
    let moov = [
        atom(b"mvhd", &movie, &[]),
        atom(b"trak", &[], &trak.concat()),
        atom(b"mvex", &[], &trex),
    ];
    let ftyp = atom(b"ftyp", &[], b"iso6\0\0\0\0iso6mp41");
    [ftyp, atom(b"moov", &[], &moov.concat())].concat()
}

pub(crate) fn fragment(number: u32) -> Vec<u8> {
    let traf = [
        atom(b"tfhd", &[0x20000, 1], &[]),
        atom(b"tfdt", &[0, (number - 1) * 1024], &[]),
        atom(b"trun", &[1, 1, 0], &[]),
    ];
    let boxes = [
        atom(b"mfhd", &[0, number], &[]),
        atom(b"traf", &[], &traf.concat()),
    ];
    let mut bytes = atom(b"moof", &[], &boxes.concat());
    let n = bytes.len();
    // trun.data_offset points past the mdat header to a silent AAC stereo pair.
    bytes[n - 4..].copy_from_slice(&(n as u32 + 8).to_be_bytes());
    bytes.extend(atom(b"mdat", &[], &[0x21, 0x10, 0x04, 0x60, 0x8c, 0x1c]));
    bytes
}
