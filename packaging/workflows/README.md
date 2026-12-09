# Workflows waiting to be moved into place

The assistant may not write to `.github/workflows/`, so the two workflows of decision 013
are kept here. Move them into place, then commit:

```bash
mv packaging/workflows/libmpv.yml packaging/workflows/release.yml .github/workflows/
rm packaging/workflows/README.md
git add -A .github/workflows packaging/workflows && git commit -m "ci: libmpv workflow and libmpv in releases"
```

- `libmpv.yml` (new): builds libmpv under the LGPL and publishes it for a `libmpv-*` tag.
- `release.yml` (changed): downloads that libmpv and puts it into the app archives.
