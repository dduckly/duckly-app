# 016: A Discover screen

- **Status:** accepted
- **Context:** Home shows the first line of every feed catalog. Stremio's Discover lets a
  user browse any catalog of their addons, filtered by kind and genre, without end. The
  engine already serves one catalog with paging (`EngineHandle::shelf`, `LoadMore`) and
  the catalogs' extras (`genre` options) in `AddonView.catalogs`.
- **Decision:**
  - A **Discover** entry in the top bar, after Home and Library. Addons moves to the icons
    on the right, before Downloads and Settings.
  - The screen offers the catalogs of the enabled addons that need nothing (feeds and
    searchable ones) and those whose only required extra is a genre from a list (they
    start with its first genre). It picks a kind (movies, series, …), one of that kind's
    catalogs and, when the catalog has genres, a genre ("All" unless one is required).
  - The titles are one long poster grid in a lazy list; when its last line comes into
    sight the next page is asked for (once until it arrives).
  - The catalog is followed only while Discover is open; a pick made before (the first
    catalog, when the addons arrive) starts when it first opens. ⌘R asks again.
- **Not done:** other extras than `genre` (an addon's own filters), remembering the last
  pick across restarts.
