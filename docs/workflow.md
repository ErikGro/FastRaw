# Workflows

Common ways to browse and edit raw photos, from three starting points to the export. FastRaw
supports the green steps so far.

```mermaid
flowchart TD
    single([One photo])
    shoot([New shoot])
    archive([Older photos])

    subgraph browsing [Browse]
        import[Import from the card]
        cull[Rate and reject]
        find[Find by folder, date, rating or metadata]
        version[Create another version]
    end

    merge[Merge HDR, panorama or focus stack]

    subgraph editing [Edit]
        open[Open the raw photo]
        tone[Adjust exposure, temperature, tint and contrast]
        refine[Crop, correct the lens, reduce noise, mask]
        save[Save the edits]
        sync[Copy the edits to similar photos]
        external[Retouch in a pixel editor]
    end

    export([Export])

    single --> open
    shoot --> import --> cull
    archive --> find
    cull -->|keepers| open
    cull -->|bracketed or overlapping shots| merge --> open
    find -->|continue the edit| open
    find -->|keep the old edit| version --> open
    open --> tone --> refine --> save
    save --> export
    save -->|rest of the series| sync --> export
    save -->|needs pixel work| external --> export

    classDef supported fill:#2e7d32,stroke:#1b5e20,stroke-width:3px,color:#ffffff
    class open,tone supported
```

| Workflow | Path |
| --- | --- |
| Single photo | Open, adjust, refine, save, export |
| Shoot | Import, cull, edit one photo, copy its edits to the series, export all |
| Archive | Find, continue the edit or create another version, export |
| Merge | Import, cull, merge the shots, edit the result, export |
| Pixel editor | Edit, save, retouch in Photoshop or GIMP, export |
