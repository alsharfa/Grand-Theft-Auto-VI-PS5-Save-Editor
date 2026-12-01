package main

import (
	"path/filepath"

	"gta-character-editor/presets"
)

type vehicleEditionResult struct {
	presets.Summary
	Name string `json:"name"`
}

// Return the scan result even if the user decides not to save a custom editor.
// The first picker may be cancelled before there is a donor to report.
func vehicleEdition(bundle oneBundle, chooseDonor, chooseDestination func() (string, error)) (*vehicleEditionResult, error) {
	donor, err := chooseDonor()
	if err != nil || donor == "" {
		return nil, err
	}
	updated, summary, err := presets.Add(bundle.files[engineName], donor)
	if err != nil {
		return nil, err
	}
	result := &vehicleEditionResult{Summary: summary}
	if len(updated) == 0 {
		return result, nil
	}
	name, err := chooseDestination()
	if err != nil {
		return nil, err
	}
	if name == "" {
		return result, nil
	}
	edition, err := bundle.packageWithEngine(updated)
	if err != nil {
		return nil, err
	}
	if err = saveOneEdition(name, edition); err != nil {
		return nil, err
	}
	result.Name = filepath.Base(name)
	return result, nil
}
