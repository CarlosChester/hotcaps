// Puts icons into a program, so Windows shows them. Both build scripts include this file. It writes
// the format that the linker reads (.res), which saves a library that only does this.

/// The first icon is the one of the program itself.
fn embed_icons(files: &[&str]) {
    let mut res = Vec::new();
    // A .res file starts with an empty resource.
    add(&mut res, 0, 0, &[]);
    let mut id = 0u16;
    for (index, file) in files.iter().enumerate() {
        println!("cargo::rerun-if-changed={file}");
        let icon = std::fs::read(file).unwrap();
        let count = u16::from_le_bytes([icon[4], icon[5]]) as usize;
        // The group lists the pictures by number, where the file has their place.
        let mut group = icon[..6].to_vec();
        for entry in icon[6..].chunks(16).take(count) {
            let number = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
            let (size, place) = (number(8), number(12));
            id += 1;
            add(&mut res, 3, id, &icon[place..place + size]);
            group.extend(&entry[..12]);
            group.extend(id.to_le_bytes());
        }
        add(&mut res, 14, index as u16 + 1, &group);
    }
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("icons.res");
    std::fs::write(&path, res).unwrap();
    println!("cargo::rustc-link-arg-bins={}", path.display());
}

fn add(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    // The size of this header, then the kind and the number, each marked as a number.
    res.extend(32u32.to_le_bytes());
    for number in [0xFFFF, kind, 0xFFFF, id] {
        res.extend(number.to_le_bytes());
    }
    // Versions, flags and language: not used.
    res.extend([0; 16]);
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
