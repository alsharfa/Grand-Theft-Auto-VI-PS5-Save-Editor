package main

type fieldRange struct {
	Min, Max int64
}

// RangeFor returns the writable interval for this owner. Some limits depend on
// the character's other saved balances even when both wallets have the same cap.
func (f Field) RangeFor(who string) (min, max int64) {
	if r, ok := f.Limits[who]; ok {
		return r.Min, r.Max
	}
	return f.Min, f.Max
}
