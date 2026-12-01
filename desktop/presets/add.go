// Package presets imports registered vehicle placements from decoded story saves.
package presets

import (
	"fmt"
	"path/filepath"
	"sort"
)

// Summary describes the contents of the chosen donor, including readable
// placements and any members of a multi-slot ZIP that could not be read.
type Summary struct {
	Source        string   `json:"source"`
	ReadableSlots int      `json:"readableSlots"`
	Added         []string `json:"added"`
	Duplicates    int      `json:"duplicates"`
	Skipped       int      `json:"skipped"`
	Unavailable   []string `json:"unavailable"`
}

// Add returns a new native editor image with the donor's additional vehicle
// placements. An unchanged catalogue produces a nil image. The caller owns
// publication of its portable application; neither input is modified.
func Add(editor []byte, donorPath string) ([]byte, Summary, error) {
	report := Summary{Source: filepath.Base(donorPath), Added: []string{}, Unavailable: []string{}}
	if len(editor) > 256<<20 {
		return nil, report, fmt.Errorf("editor exceeds supported size")
	}
	app, err := isApp(editor)
	if err != nil {
		return nil, report, err
	}
	donor, err := donorFile(donorPath, app.supported)
	report.ReadableSlots = donor.readable
	report.Skipped = donor.skipped
	report.Unavailable = append(report.Unavailable, donor.unavailable...)
	if err != nil {
		return nil, report, err
	}

	seen := make(map[place]bool)
	var extra []preset
	for _, row := range donor.rows {
		key := row.key()
		if app.known[key] || seen[key] {
			report.Duplicates++
			continue
		}
		seen[key] = true
		extra = append(extra, row)
	}
	if len(extra) == 0 {
		return nil, report, nil
	}
	sort.SliceStable(extra, func(i, j int) bool {
		if extra[i].Name != extra[j].Name {
			return extra[i].Name < extra[j].Name
		}
		return extra[i].key().garage < extra[j].key().garage
	})
	image, err := app.build(extra)
	if err != nil {
		return nil, report, err
	}
	for _, row := range extra {
		location := "outside"
		if !row.Street {
			location = fmt.Sprintf("garage 0x%08X", row.key().garage)
		}
		report.Added = append(report.Added, fmt.Sprintf("%s (0x%08X) · %s", row.Name, row.Model, location))
	}
	return image, report, nil
}
