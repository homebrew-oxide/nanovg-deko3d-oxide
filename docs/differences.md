# Differences from nanovg-deko3d

This page is for people who know nanovg-deko3d. Every public function has a counterpart or is covered by `core` and `alloc`. To find one, search the API docs for the C name: items carry it as a `doc(alias)`.

## In C and here

| In C | Here |
|---|---|
| `nvgCreateDk`, `nvg::DkRenderer` | `Context::new(flags)` and `Renderer::new(&device)` |
| `nvgDeleteDk` | Drop |
| `nvgEndFrame` | `renderer.draw(&mut queue, context.end_frame())` |
| `nvgMoveTo(vg, x, y)` and the like | Methods of `Context`: `context.move_to(x, y)` |
| `nvgRGBA`, `nvgHSLA`, `nvgLerpRGBA` | `Color::rgba`, `Color::hsla`, `Color::lerp` |
| `nvgLinearGradient`, `nvgImagePattern` and the like | `Paint::linear_gradient`, `Paint::image_pattern` |
| `nvgTransformRotate` and the like | `Transform::rotate`, `multiply`, `inverse` |
| `NVG_ALIGN_CENTER \| NVG_ALIGN_TOP` | `(HorizontalAlign::Center, VerticalAlign::Top)` |
| `nvgText(vg, x, y, start, end)` | `context.text(x, y, &text[start..end])` |
| `nvgTextBreakLines` with `row.next` | `Context::text_break_lines` with `row.rest` |
| Image 0, font -1 | `Option` or `Result` |
| `romfs:/shaders/*.dksh` | Nothing to do, the shaders are part of the program |
| `CApplication` | The trait `Application`, and `dk_framework::run` |
| `CMemPool::allocate`, `Handle::destroy` | `MemPool::allocate`, and drop of the `Slice` |
| `CExternalImage`, `LoadFile` | `ExternalImage`, `load_image`, `load_file` |
| `CShader`, `CCmdMemRing`, `CDescriptorSet` | `Shader`, `CommandBuffer`, `ImageDescriptorSet` and `SamplerDescriptorSet` of `deko3d` |

The renderer for OpenGL (`nanovg_gl.h`) is not here.

## Behavior

### Drawing

- The size of the view comes from `begin_frame`, not from the constructor of the renderer.
- The depth test is off while the renderer draws. deko3d turns it on by default.
- Calls that draw nothing, such as a fill without a path, are not in the frame.
- The renderer waits for the GPU before it writes to vertices that are in use.
- `ImageFlags::GENERATE_MIPMAPS` only selects a filter, as in nanovg-deko3d.

### Text

- A context holds any number of fonts, fallback fonts and characters in a name.
- Text below 0.2 pixels is not drawn.
- Kerning next to a character of a fallback font comes from the first font, as in fontstash.

### Images

- Broken files are errors: cut compressed data, colors outside of the palette, sizes of 0.
- PNG files from Apple tools always get normal colors. In C this is an option.
- PNG files with 16 bits per channel, JPEG files with four channels and compressed BMP files are errors, as in the stb_image of nanovg-deko3d.

### Main loop

- `dk_framework::run` waits for the system while the program has no focus. `CApplication` asks again and again.

## Problems of nanovg-deko3d that are not here

| Area | In nanovg-deko3d |
|---|---|
| Transparent strokes | `NVG_STENCIL_STROKES` draws them twice, so they are too dark |
| Paths | `nvgQuadTo` and `nvgArcTo` after a shape such as a rectangle start at a wrong point |
| Blending | The alpha destination factor is lost, so `nvgGlobalCompositeBlendFuncSeparate` gives other colors |
| Font images | After the font texture was full, some of its older images are never freed |
| Text bounds | The bounds of a line are wrong when 0 is at the lower left corner |
| Fonts | Glyphs that are made of scaled parts are scaled twice |
| PNG files | Palettes and gray with less than 8 bits per channel come out wrong |
| BMP files | Wrong colors or positions with some headers and color masks |
| PSD files | A row that is too long writes past the image |
| HDR files | An empty packet never ends |
