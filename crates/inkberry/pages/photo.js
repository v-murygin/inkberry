// Makes a photo small enough for the board before it is uploaded: upright, a JPEG, and without
// what the camera wrote into the file, like the place. HEIC works where the browser can read it.

// The board refuses anything larger; see `photos/intake.rs`.
const MOST_PIXELS = 2_000_000;
const LONGEST_SIDE = 8192;

/**
 * Still fills a panel whose longer side is `panelSide`, whichever way it hangs. Rejects if the
 * browser cannot read the file.
 */
export async function shrinkPhoto(file, panelSide) {
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    const { naturalWidth: width, naturalHeight: height } = image; // already turned by EXIF
    const scale = Math.min(
      1,
      panelSide / Math.min(width, height),
      LONGEST_SIDE / Math.max(width, height),
      Math.sqrt(MOST_PIXELS / (width * height)),
    );
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.floor(width * scale));
    canvas.height = Math.max(1, Math.floor(height * scale));
    const context = canvas.getContext("2d");
    context.fillStyle = "white"; // JPEG has no transparency
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.imageSmoothingQuality = "high";
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    const photo = await new Promise((done) => canvas.toBlob(done, "image/jpeg", 0.92));
    canvas.width = 0; // iPhones free its memory late otherwise
    if (!photo) throw new Error("the browser could not write the picture");
    return photo;
  } finally {
    URL.revokeObjectURL(url);
  }
}
