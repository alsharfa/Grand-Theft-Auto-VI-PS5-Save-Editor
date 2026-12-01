package main

import (
 "os"
 "testing"
)

func TestReadReferenceAmounts(t *testing.T) {
 path:=os.Getenv("GTA_REFERENCE_AMOUNTS");if path==""{t.Skip("set GTA_REFERENCE_AMOUNTS")}
 d,err:=OpenDocument(path);if err!=nil{t.Fatal(err)}
 fields,_,err:=d.Fields(manualSlot);if err!=nil{t.Fatal(err)}
 for _,f:=range fields{
  if f.Group!=vehicleStorageGroup && f.ID!="wallet" && f.Name!="Adrenaline"{continue}
  for _,who:=range []string{"Jason","Lucia"}{if v:=amount(f,who);v!=nil{t.Log(who,f.Name,*v)}}
 }
}
