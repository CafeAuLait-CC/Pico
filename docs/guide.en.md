# Pico User Guide

[简体中文](guide.md)

![Welcome to Pico](welcome-en.png)

## Getting Started

### Browse & Edit

Choose Open Sample Image to try Pico. Press ⌘/ to search this guide, even before opening a file. Drop an image, press ⌘O to open a file or ⌘V to paste. A single image opens in Browse. Clicks leave its pixels untouched. Drag to pan, scroll to zoom or double-click to toggle actual size. Choose Edit and pick a tool to reveal its controls.

![Browsing a single image](browse-en.png)

### Controls and Language

Choose View → Language to switch between System Default, English and 简体中文. With System Default, Pico uses Simplified Chinese when Chinese is first in your language list. All other systems use English. macOS remembers your choice.

Choose a tool on the left and adjust its settings on the right. Press Return to apply a preview or Esc to cancel. Tab moves between controls. Use Option-Tab when Tab cycles annotations or selections. Choose Done to return to Browse.

Tab to a slider value and use the arrow keys to fine-tune it. Hold Shift for steps of ten. Option-click a slider with a zero mark to return to zero. The percentage between − and + shows the current zoom. Click it for actual size, or press ⌘0 to fit the window.

### Open a Smaller Copy

Use the File menu to limit the long edge to 4096 or 2048 pixels. Small images keep their size. This opens a separate copy. SVGs become bitmaps and animations yield a still frame.

### Recent Files

The welcome screen shows the three most recent images. File → Open Recent lists up to ten. All windows share the list until you quit. Samples, clipboard images and batch jobs stay out of the list.

### Light and Dark Appearance

Use View → Appearance to follow macOS or choose a light or dark interface. This also updates the transparency grid. Custom preview colors and exported pixels stay the same.

### Nearby Images

Use ⌥← or ⌥→ to move between images in the folder. File names sort numerically. Refresh the folder list from File to include new images. Open another window to keep your current edits.

### Read Long Screenshots

Press ⌘2 to fit width or ⌘3 to fit height. Scroll or use Page Up and Page Down. Home and End jump to the ends. Press ⌘0 to fit the whole image.

### Viewer

Press F to hide the panels. Hold Space to see the original. Use the arrow keys to move between files and Tab to show thumbnails. Press F or Esc to resume editing.

### Find Tools

Press ⌘K and type a tool name in English or Chinese. Use the arrow keys and Return to open it. Press ⌘/ for this guide. Switching tools applies the current preview.

### Pin Favorite Tools

Select a search result and press ⌘P or click its pin. Pinned tools appear first when the query is empty. Repeat to unpin. macOS remembers pins across languages.

### Type a Command

Try `800 × 600`, `w 800`, `h 600` or `50%` in ⌘K. Enter `#fff → #333` to recolor or `#fff -> transparent` to cut out white. Try `WebP 300KB` for a size preview.

### New Canvas

Press ⇧⌘N. Set dimensions and choose transparency, a solid color or a three- or six-digit hex value. An existing image stays in its own window.

### Generate a QR Code

Enter a URL or text. Press Shift-Return for a new line. Adjust pixels per module and error correction, then copy a PNG, create an image or place it on the current canvas. Keep the white margin intact.

### Undo & Export

Changing tools or exporting applies your preview. Press ⌘Z to undo. Use History to revisit a step. A new edit replaces later steps. Use ⌘D to keep a separate version or ⌘C to copy the preview.

### Quick Export

Press ⌥⌘S to export a uniquely named copy beside the original with the current settings. Use ⇧⌘S to choose a location. A canvas or pasted image always asks for a destination.

### Stop an Export

Click Stop or press Esc. The current image or frame may take a moment. Completed files remain in the output folder. A canceled animation leaves the original intact.

### Precise Values

Click a slider value to type a number. Use ↑ and ↓ for small steps or hold Shift for larger ones. Return confirms, Esc cancels and Tab advances to the next field.

### Reuse Adjustments

Press ⌥⌘C to copy a preview or the last supported step. Press ⌥⌘V in the target window. Look for the copy icon in History. Local strokes and subject masks stay with their image.

### Sample Colors

Press I to see a magnified 9 × 9 area, pixel coordinates, RGB and alpha. Click to copy the hex value. Use [ and ] to change the sampling area. Press G at high zoom for a pixel grid.

### Compare a Preview

Choose Compare and drag the divider. The left side shows the previous state. If the dimensions differ, switch between full images instead. Press Space or Esc to return.

### Compare Images

Choose a reference from the original, history, clipboard or disk. Fit it to the current dimensions or compare original pixels. Raise the threshold to ignore minor compression noise. Fully transparent colors are ignored.

### Inspect Each Change

In the difference view, press Tab or Shift-Tab to visit nearby groups of changed pixels. Pico lists up to 128 groups in reading order. Press ⌘0 to zoom out.

### Align Screenshots

Use automatic alignment for screenshots at the same scale. For repeated patterns, set the reference offset manually. Arrow keys move one pixel, Shift moves ten. Only the overlap counts toward the difference.

### Before and After

Export the comparison as a separate PNG. Split mode preserves the reference offset. Side by side shows both complete images.

## Color and Transparency

### Selection and Fill

Choose the pixels to affect first. Then choose a replacement color, transparency or a new background. Check the preview before applying.

### Replace White

Choose Near White, adjust the white threshold and pick a fill. Limit the region to connected pixels to keep separate white details intact.

### Canvas Context Menu

Right-click the image for actions at that position. Check the current tool before sampling a source or destination color.

### Remove a Solid Background

Choose Recolor and sample the background. Select Cutout and increase tolerance gradually. Use connected selection to keep similar colors inside the subject. Inspect the outline against a contrasting backdrop.

![Recolor and Cutout](key-en.png)

### Sample Several Colors

Shift-click different shades to extend the selection. Use a low tolerance first. Remove unnecessary samples when details start to disappear.

### Protect a Color

Use the protect option to sample a color to preserve. Adjust the protection range while looking at details close to the background color.

### Hue and Brightness

Choose a hue or luminance range to pick related colors. Narrow the range to protect neighboring hues or shadows and inspect the mask before filling.

### Gradient Fill

Choose a gradient in the fill options. Set the stops and direction. Adjust opacity to keep some original texture visible.

### Replace Multiple Colors

Create a pair for each source and destination. Sample the image or enter hex values. Check overlapping ranges before applying the replacements together.

### Shared Palette

Save frequently used colors in the palette. Select a saved swatch when editing a fill, stroke, canvas or annotation.

### Paste Colors and Create Swatches

Paste a list of hex colors into the palette. Review the recognized swatches and create a color chart for sharing.

### Check Text Contrast

Choose a foreground and background swatch. Read the contrast ratio and check the sample at your intended text size.

### Dominant Colors

Extract a palette from the image. Select representative colors to reuse in other tools. Transparent areas do not contribute visible colors.

### Isolate a Subject

Start with Isolate Subject on a supported Mac. Inspect the selection and use add and erase strokes to repair missing or unwanted areas before changing the background.

### Freehand Selection

Drag a loop around the area. Finish near the starting point. Choose whether the loop adds to or removes from the current selection.

### Ellipse and Rectangle

Choose the shape and drag between opposite corners. Use add or subtract to combine shapes. Feather the edge for soft transitions.

### Polygon Selection

Click to place corners along a straight-edged object. Close the polygon to fill the enclosed area. Zoom in to place small details accurately.

### Magic Wand

Click a connected region of similar colors. Increase tolerance to reach more tones. Add separate regions with additional samples.

### Paint Similar Colors

Constrain a brush stroke to colors near the sample. Use smaller strokes and reduce tolerance where two objects meet.

### Background Adjustments

First isolate the subject or select the background. Choose Background and adjust blur or color. If nothing changes, check the mask and use a textured area to judge blur. A flat color looks the same after blurring.

### Inspect Edges

Switch between the checkerboard, black, white and a custom preview background. Zoom in to spot fringes. Preview colors stay out of the exported image.

### Snap to Edges

Use edge refinement to bring a rough selection closer to a visible boundary. Keep the radius small around fine hair and thin lines.

### Remove Color Fringes

Use edge cleanup to reduce the old background tint around translucent pixels. Compare against both light and dark colors before exporting.

### Remove Specks and Fill Holes

Set a small area limit for isolated fragments or gaps in the selection. Check dots, punctuation and enclosed shapes before increasing the limit.

### Reuse a Selection

Press M to preview the mask. Expand Mask Actions to copy, save or reuse the selection. Press M again to check the result. Check its alignment and polarity after loading it, especially if you cropped or resized the source.

### Fix Edges and Masks

Adjust alpha to contract, expand or soften the edge. Use a mask to control transparency. Invert it if the wrong part of the image disappears.

### Separate Transparent Objects

Start with an image containing transparent gaps. Review the detected pieces, discard small specks and export the remaining objects separately.

### Extract Lines

Choose the line color and adjust the cutoff until the paper disappears. Check fine strokes on a dark preview background. Export as PNG to keep transparency.

### Color to Alpha

Sample the background to convert its contribution to transparency. This works well for antialiased artwork. Inspect the result over its intended destination color.

### Outline

Choose a width and color for the stroke around an object with transparency. Allow space around the edges to avoid clipping.

### Replace Background

Remove the original background first. In Canvas, choose a solid color or a background image. Adjust fit and placement, then check the edges at actual size.

## Vectors and Icons

### Convert SVG

Open an SVG and export PNG for a bitmap. To convert a bitmap to SVG, choose color tracing, monochrome or original pixel colors. Zoom in to check transparency and small details.

### Compress with SVGZ

Open SVGZ like SVG. For a smaller vector file, select SVG and enable SVGZ compression. Make sure the receiving app supports gzip-compressed SVG.

### Use Text Color

Enable currentColor for preserved vectors or monochrome SVG output. Fills, strokes and gradient stops inherit the surrounding text color when embedded in a compatible page.

### Trace Contours

Use curves for smooth illustrations or simplified curves for fewer nodes. Choose straight segments for geometric objects and pixel edges for sharp steps.

### Trace Translucent Artwork

Enable layered transparency in color tracing for soft shadows and overlapping colors. Compare the result on a dark background as well as a light one.

### Monochrome and Pixel Colors

Use dark or light mode to select by brightness. Choose alpha for a silhouette. To keep the source colors and square edges, choose original pixel colors.

### Zoom into SVG

Switch between vector and pixel previews in the bottom bar. Vector mode redraws visible paths as you zoom, making thin strokes easier to sample.

### Recolor Vectors

Open Vector Colors in Recolor. Click a swatch or a shape, then enter the new value or choose a palette color. Preview several replacements together.

### Remove a Vector Background

Use the background removal command in Vector Colors for artwork with a solid full-size base layer. Inspect other paths that share the same fill.

### Batch Vector Colors

Set global color and opacity replacements in an SVG. Start batch recoloring, add SVG or SVGZ files and check how the changes apply to each file.

### Change a Single Path

⌘-click a solid fill or stroke in Vector Colors. Check that only one instance is selected before changing its color, opacity or visibility.

### Gradient Stops

Select a gradient or ⌘-click its area on the canvas. Choose a stop from the list to edit its color and opacity. Both linear and radial gradients are supported.

### Edit SVG

Use quarter turns, flips and padded resizing to retain paths. Enable vector annotations to turn text into outlines. Check the available SVG options before exporting.

### Vector Avatars

Open an SVG, choose Avatar in Resize and drag to compose the picture. Enable vector cropping to retain paths and gradients when exporting SVG.

### Copy Code

Paste SVG source or an image data URL to open it. In Export, copy the output as a data URL or copy SVG source after tracing.

### App Icons

Export ICNS for ten macOS icon representations from 16 to 1024 pixels. Choose ICO for Windows. Inspect the smallest sizes to check legibility.

### Export Sizes

Open Export Sizes and choose square icons, long edges or multiples of a base width. Set up to twelve sizes and choose PNG, JPEG or lossless WebP.

## Crop and Print

### Crop & Redact

Drag a crop box or trim transparent or solid borders automatically. Set a margin to preserve space. To hide private details inside the frame, use solid covers in Retouch and inspect the exported copy.

### Fixed Output

Enter exact dimensions or choose a preset. Drag the frame to compose the shot. The selected area scales to the requested output size.

### Copy Several Regions

Drag a crop box and press ⌘C to copy a PNG or open the selection in a new window. Move the same box to the next region without applying the crop.

### Portrait Composition

On macOS, crop to faces and choose a face with the arrows. Try a square, 5∶7 or custom aspect ratio. Use the group option to include multiple people.

### Resize and Make Avatars

Press 3. Keep proportions, fill the frame, add padding or stretch. Choose Avatar for a circular 512 × 512 image. Change the edge length and drag the picture to position it.

### Blurred Padding

Choose padding and a portrait, landscape or square canvas. Drag the foreground into position. Use blur to fill the extra space with an enlarged copy of the image.

### Print Layout

Enter the physical dimensions in millimeters and choose a DPI value. Select an ID photo, print or paper preset and check the page layout before exporting.

### Change Print Resolution

Embed print resolution when exporting PNG, JPEG or TIFF. This changes physical print size while keeping the same pixel count unless you also enable resizing.

### Slice Images

From Crop, open Slice. Keep the current box as your first slice or use a grid or fixed dimensions. Check each slice before exporting separate files.

### Paginate a Tall PNG

Use the File menu to open a tall PNG for pagination. Arrange pages on the smaller preview. The original file supplies the pixels for output.

### Long Screenshot to PDF

Open Slice, choose a multipage PDF and run automatic pagination. Check page breaks in width-fit view and adjust breaks that cross important text.

### Animate Slices

Choose animation in Slice. Grid frames run left to right and top to bottom. Set spacing to skip gaps between sprites and preview the timing.

## Color Adjustments and Retouching

### Adjust

Press 4 to see the histogram. Try automatic levels or adjust highlights, shadows and midtones separately. An increase of 1 EV doubles linear exposure.

### Manual Levels

Move the black point right to deepen shadows and the white point left to brighten highlights. Use values from 0 to 255 for precise control.

### Curves

Drag a control point vertically or enter an output value. Double-click to reset one point. Lift the shadows while keeping the highlights steady to reveal darker details.

### Color Channels

Select a hue family or sample a color in the original image. Adjust that range’s hue, saturation and lightness independently.

### Filters

Press 7 and choose an effect. Inspect noise reduction or sharpening at actual size with ⌘1. Drag the center of a vignette to position it.

### Match a Reference

Choose a reference photo or paste one. Start with color only to match warmth, or brightness only to preserve the original hues. Adjust the strength gradually.

### Limit the Palette

Choose two to eight colors from the image, shared palette or clipboard. Preview large flat areas and gradients before exporting.

### Local Color

Draw a rectangle or press B to paint a selection. Adjust local exposure, contrast, highlights, shadows, saturation or temperature. Use a soft edge for gradual transitions.

### Clone a Texture

Select the clone tool. Click a clean source area, then paint over the defect. The cross indicates where the texture comes from. Sample again when the surface changes.

### Brush

Press B and paint over an irregular area. Choose mosaic, blur, solid cover, erase or repair. Repair works best on small spots surrounded by a uniform surface.

### Spotlight

Select a region to keep clear. Dim or desaturate its surroundings. Enable outside-only processing to apply other local effects to the background.

### Reuse Redactions

Draw solid rectangles over private details. Copy them and press ⌥⌘V on another screenshot with the same layout. Verify the position on each page.

### Detect Faces and Barcodes

On macOS, select faces or barcodes in Retouch to create boxes around detected areas. Check for missed items and adjust the margins before exporting.

## Annotations and Watermarks

### Annotate Screenshots

Press 8. Pick an arrow, rectangle, ellipse, line, pen or highlighter and drag on the canvas. Hover over a tool for its name.

### Callouts

Enter a caption in the text tool and press Return. Choose a leader and drag from the feature to the label position. Click once for automatic placement.

### Choose a Font

Open the font list below a text annotation or watermark. Filter by name and preview the current text. Use ↑ and ↓ to select and Return to confirm.

### Edit Annotations Again

Reopen the last annotation group or choose a group in History. Click a mark or press Tab to cycle through it, then adjust its appearance or position.

### Measure Distances

Draw a line or arrow to read its pixel length. Rectangles and ellipses show bounding dimensions. Enable measurement labels to include the numbers in the image.

### Magnifier

Drag from the detail to where the enlarged view should appear. Choose a diameter and 2× to 8× magnification. Move the two centers independently to refine the result.

### Copy or Move a Region

Select the source rectangle and make an overlay. Drag the copy to its destination. Check the source area when using the move option.

### Paste as Overlay

Copy an image and choose Paste as Overlay. Drag to position it, resize it with the handles and adjust opacity before applying.

### Perspective Overlay

Switch to four-corner placement. Drag each corner onto the corresponding corner of a surface, such as a sign or screen. Keep the corners in order.

### Signatures and Icons

Use a transparent PNG for a signature or icon. Remove a solid paper background first if necessary, then position the overlay and check thin lines.

### Blend Modes

Preview the overlay or watermark against the image. Multiply darkens lighter areas and Screen lightens darker ones. Adjust opacity for a subtler result.

### Watermark

Choose text or an image. Set the anchor, margins, scale and opacity. Use tiling for repeated marks. Check placement on light and dark areas.

## Documents and Animation

### Straighten & Perspective

Press 9 and drag along a horizontal or vertical line. For a photographed page, choose perspective correction, position the four corners on the paper and preview the result.

### Straighten Text Lines

In Straighten, estimate the tilt from lines of text within ±12°. Check the baseline and adjust manually if the page has sparse text or mixed angles.

### Free Rotation

Press 9 and choose Rotate. Drag around the center. Hold Shift to snap in 15° increments. Check the corners before applying.

### Recognize Text

On macOS, press T. Drag around the text or press Return for the entire image. Select recognized blocks and copy the text. Review names and numbers before use.

### Proofread Lines

Choose a line to highlight its location in the original. Edit the recognized words, press Return to confirm or Esc to discard your correction.

### Screenshot to Table

Select the table with T, recognize it and arrange the results into a table. Select individual blocks first to exclude unrelated text. Review columns before copying.

### Read QR Codes and Barcodes

On macOS, press T and choose barcode recognition. Leave white space around the symbol when drawing the scan area. Check the decoded text before opening a URL.

### PDF to Images

Open a single PDF on macOS. Use the arrow keys or enter a page number. Set the rendering resolution, then open the current page or export pages as images.

### Crop PDF Pages

Choose the page crop option in PDF preview. Drag to keep a region or enter the position and dimensions in pixels. Check pages with different proportions.

### Export PDF

Choose PDF in Export for one image. Batch conversion creates separate files. Use Make PDF to combine multiple images in the displayed order.

### Searchable PDF

On macOS, enable text recognition in PDF export. Select a recognition language for the document. Search the result and verify that the relevant words can be selected.

### Extract Animation Frames

Open a multiframe GIF, WebP or APNG on macOS. Scrub the timeline or enter a frame number. Open a frame for editing or save a range.

### Frame Sheets

Choose a frame sheet, set the range and sampling interval and review the layout. Reuse a crop to remove repeated borders across frames.

### Trim and Change Speed

Set the start and end frames and playback speed. Press Space to play or pause. Esc pauses playback before closing the preview.

### Animation Size Limit

Set a maximum size in KB when saving an animation, combining images or animating slices. Use zero to remove the limit. Check the output dimensions and timing.

### Reverse and Ping-Pong

Choose forward, reverse or back-and-forth playback. Frames are sampled before reordering. Their individual durations follow them.

### Crop an Animation

Choose the crop option in animation export. Drag a rectangle or use a centered ratio. Hold Shift for a square. Preview the full range for moving objects.

### Recolor an Animation

Select a representative frame and estimate the background from its edges. Adjust tolerance and preview other frames to catch colors that appear later.

## Export and File Information

### Choose a Format

Press ⌘S. Choose a file format, then review its options. Use PNG for transparency, JPEG for opaque photos and SVG for supported vector artwork.

### Compare File Sizes

Open Compare Sizes to encode several alternatives at the original dimensions. Select a result to inspect image quality and its estimated storage savings.

### Compress Images

Select JPEG or lossy WebP and enable a file size limit in KB. Check the suggested quality. If the target is too small, allow resizing or increase the limit.

### Compress PNG

Use fast lossless encoding for everyday work. Optimized mode tries more compact lossless representations. Indexed mode limits the color count and can change the image.

### Limit a Transparent PNG

Choose indexed PNG and specify the maximum size in KB. Check translucent edges against a contrasting background. Allow resizing if the color reduction is too severe.

### Locate Compression Changes

Choose an encoded preview or a row in Compare Sizes. Locate differences in the detail comparison to inspect areas most affected by encoding.

### Inspect Fine Detail

Open the detail view after generating a preview. Drag the box over small text, hair and gradients to compare the same area before and after encoding.

### Clear Hidden RGB

Enable RGB cleanup to clear residual color in fully transparent pixels. Check translucent pixels separately if you can still see a fringe.

### Image Information

Press ⌘I or click the dimensions at the bottom left. Inspect original and current dimensions, aspect ratio, transparency, dominant colors and available file metadata.

### Save a Clean Copy

For a supported static JPEG, PNG or WebP, save a cleaned copy from Image Information. This strips supported metadata directly from the source file. Export separately to include edits.

### Batch Metadata Removal

Add photos or folders to Batch and select Strip Metadata Only. Preview the results and inspect the reported changes before choosing the destination.

## Batch Processing and Layout

### Batch Conversion

Drop several images or a folder. Drag rows to reorder files. The conversion, layout, PDF and animation modes share the same order. Preview a representative image first.

### Include Subfolders

Choose Subfolders in Batch to import nested folders. Check the file list and naming pattern before exporting files that share the same base name.

### Batch Watermarks

Add a text or image watermark in Batch. Set the color, size, opacity and position. Preview both portrait and landscape files.

### Number Proofs

Enable per-file fields in a text watermark. Insert the original name, sequence number or parent folder. Review the result after sorting the queue.

### Find Similar Images

Put the reference first in the batch list and run the similarity check. Review visually similar candidates individually. Use duplicate detection to verify exact file matches.

### Check Duplicates

Run the duplicate check below the file list. Only byte-for-byte identical files match. Different encodings of the same picture can still look alike.

### Batch Rotate and Flip

Open Rotate & Flip in conversion or PDF mode. Choose an orientation change and review mixed portrait and landscape scans before exporting.

### Match Width or Height

Choose a common width, height, long edge or short edge. The other dimension scales proportionally. Check whether small originals need enlargement.

### Custom File Names

In the right sidebar of Convert, enable Custom File Names. Combine text with `{name}`, `{index}` and `{folder}`. Try `{folder}-{index}-{name}`. Both English and Chinese fields work in saved presets.

### Save a Preset

Choose Save Preset to write settings to JSON. Load the preset in a later batch and verify the output format and dimensions with the new images.

### Batch Auto Trim

Choose transparent or solid borders. Start with a small tolerance on scans and increase it until the border disappears. Check pale content near the edge.

### Batch Crop

Draw a crop in the single-image editor. Before applying it, open Batch and reuse the crop. Choose proportional placement for images of different sizes.

### Uniform Canvas and Background

Choose fixed dimensions in Batch. Set the size and background. Fit images with padding to keep all content or fill the frame and inspect the crop.

### Preview a Batch

Select Preview beside a file to inspect actual encoding, output dimensions and size. Move through the queue with arrow keys. Review any reused edits before exporting.

### Correct Scanned Pages

Expand document correction. Enable automatic straightening by text lines to measure each page independently. Inspect pages with sparse text or strong shadows.

### Make an Animation

Add 2 to 128 images in Make Animation. Drag to reorder or sort by name. Set frame timing and preview the loop before saving.

### Join Images

Choose Join Images. Drag rows into order, choose a layout and set dimensions, columns and gaps. Review the final canvas size before exporting.

### Rounded Corners and Background

Set the corner radius as a percentage of each image’s shorter side. Choose a background that works with the gaps and corners.

### Mixed Orientations

Choose equal-height rows in the grid layout. Set the total width and preferred number of photos per row. Review the final row and adjust spacing.

### Stitch Scrolling Screenshots

Add equal-width screenshots in reading order and choose scrolling screenshots. For horizontal captures, choose rightward scrolling. Inspect the seams and adjust the overlap if repeated areas remain.
