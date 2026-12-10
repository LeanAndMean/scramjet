use super::*;
use crate::agent::tests::ScratchDir;

fn scratch(name: &str) -> ScratchDir {
    let path = std::env::temp_dir().join(format!("scramjet-{name}-{}", std::process::id()));
    ScratchDir::new(path)
}

#[test]
fn text_files_and_images_go_in_file_elements_before_the_prompt() {
    let scratch = scratch("attached");
    let dir = &scratch.0;
    std::fs::write(dir.join("notes.md"), "line one\nline two").unwrap();
    std::fs::write(dir.join("empty.txt"), "").unwrap();
    std::fs::create_dir(dir.join("shots")).unwrap();
    let png = image::tests::png(3, 2);
    std::fs::write(dir.join("shots/a shot.png"), &png).unwrap();
    let paths = ["notes.md", "empty.txt", "shots/a shot.png"].map(String::from);
    let attached = Attached::read(&paths, dir).unwrap();
    let (notes, shot) = (
        dir.join("notes.md"),
        crate::os::join(dir, "shots/a shot.png"),
    );
    let text = format!(
        "<file name=\"{}\">\nline one\nline two\n</file>\n<file name=\"{}\"></file>\nWhat is \
this?",
        notes.display(),
        shot.display()
    );
    let typed = "@notes.md @empty.txt @\"shots/a shot.png\" What is this?";
    assert_eq!(
        attached.message("What is this?"),
        json!({"role":"user","content":[
            {"type":"input_text","text":text},
            {"type":"input_image","detail":"auto",
             "image_url":format!("data:image/png;base64,{}", image::base64(&png))},
        ],TYPED:typed})
    );
    // Without a prompt, the files are sent alone.
    let notes_only = Attached::read(&paths[..1], dir).unwrap();
    assert_eq!(
        notes_only.message(""),
        json!({"role":"user","content":format!("<file name=\"{}\">\nline one\nline two\n\
</file>\n", notes.display()),TYPED:"@notes.md"})
    );
}

#[test]
fn images_go_after_the_text_and_show_as_numbered() {
    let png = image::tests::png(3, 2);
    let attached = Attached::images(std::slice::from_ref(&png)).unwrap();
    assert_eq!(
        attached.message("What is this?"),
        json!({"role":"user","content":[
            {"type":"input_text","text":"What is this?"},
            {"type":"input_image","detail":"auto",
             "image_url":format!("data:image/png;base64,{}", image::base64(&png))},
        ],TYPED:"[Image #1] What is this?"})
    );
    let refused = Attached::images(&[png, b"GIF8".to_vec(), b"text".to_vec()]);
    assert_eq!(
        refused.err().unwrap(),
        "image 3 is not a PNG, JPEG, GIF or WebP image"
    );
}

#[test]
fn a_missing_or_binary_file_is_refused() {
    let scratch = scratch("attached-refused");
    let dir = &scratch.0;
    let missing = Attached::read(&["gone.txt".to_owned()], dir).err().unwrap();
    assert_eq!(
        missing,
        format!("file not found: {}", dir.join("gone.txt").display())
    );
    std::fs::write(dir.join("blob.bin"), [0xff, 0xfe, 0x00]).unwrap();
    let binary = Attached::read(&["blob.bin".to_owned()], dir).err().unwrap();
    assert_eq!(
        binary,
        format!(
            "{} is not a UTF-8 text file or an image",
            dir.join("blob.bin").display()
        )
    );
}
