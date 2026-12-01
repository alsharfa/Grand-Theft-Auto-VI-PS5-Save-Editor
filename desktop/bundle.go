package main

import(
 "archive/zip"
 "bytes"
 "crypto/sha256"
 "encoding/binary"
 "errors"
 "fmt"
 "io"
 "os"
 "path/filepath"
 "strings"
)

const engineName="GTA VI Save Editor.exe"
const bundleMagic="GTAOneFile-0180!"
const footerLen=16+8+32
const sizeLimit=128<<20
var payloadNames=[]string{engineName,"focus_repair.dll","WebView2Loader.dll"}

type oneBundle struct {stub []byte; files map[string][]byte}

// Store only the three runtime files after the normal executable image. The
// footer covers the entire ZIP and binds its exact bounds before extraction.
func readOne(data []byte)(oneBundle,error){
 var bundle oneBundle
 if len(data)<footerLen+1024 || len(data)>sizeLimit {return bundle,errors.New("incomplete single-file editor download")}
 foot:=data[len(data)-footerLen:]
 if string(foot[:16])!=bundleMagic {return bundle,errors.New("the single-file editor package is incomplete")}
 size:=binary.LittleEndian.Uint64(foot[16:24])
 end:=len(data)-footerLen
 if size==0 || size>uint64(end-1024){return bundle,errors.New("invalid embedded runtime length")}
 start:=end-int(size); payload:=data[start:end]
 digest:=sha256.Sum256(payload)
 if !bytes.Equal(foot[24:],digest[:]) {return bundle,errors.New("the single-file editor download failed its integrity check")}
 archive,err:=zip.NewReader(bytes.NewReader(payload),int64(len(payload)))
 if err!=nil{return bundle,err}
 if len(archive.File)!=len(payloadNames){return bundle,errors.New("unexpected runtime contents")}
 bundle=oneBundle{stub:data[:start],files:make(map[string][]byte)}
 for _,f:=range archive.File{
  max:=uint64(8<<20)
  if f.Name==engineName {max=96<<20} else if f.Name!=payloadNames[1] && f.Name!=payloadNames[2] {return oneBundle{},errors.New("unknown runtime file")}
  if _,dupe:=bundle.files[f.Name];dupe || f.UncompressedSize64>max || f.UncompressedSize64<128 {return oneBundle{},errors.New("invalid runtime entry")}
  rc,e:=f.Open();if e!=nil{return oneBundle{},e}
  b,e:=io.ReadAll(io.LimitReader(rc,int64(f.UncompressedSize64)+1));ce:=rc.Close()
  if e!=nil{return oneBundle{},e};if ce!=nil{return oneBundle{},ce}
  if len(b)!=int(f.UncompressedSize64)||!bytes.HasPrefix(b,[]byte("MZ")){return oneBundle{},errors.New("invalid embedded runtime image")}
  bundle.files[f.Name]=b
 }
 return bundle,nil
}
func (b oneBundle) packageWithEngine(engine []byte)([]byte,error){
 var dst bytes.Buffer
 dst.Write(b.stub)
 at:=dst.Len()
 archive:=zip.NewWriter(&dst)
 for _,n:=range payloadNames {
  raw:=b.files[n];if n==engineName {raw=engine}
  part,err:=archive.Create(n);if err!=nil{return nil,err};if _,err=part.Write(raw);err!=nil{return nil,err}
 }
 if err:=archive.Close();err!=nil{return nil,err}
 size:=dst.Len()-at; sum:=sha256.Sum256(dst.Bytes()[at:])
 dst.WriteString(bundleMagic);var n [8]byte;binary.LittleEndian.PutUint64(n[:],uint64(size));dst.Write(n[:]);dst.Write(sum[:])
 if dst.Len()>sizeLimit{return nil,errors.New("the new edition exceeds the supported portable size")}
 return dst.Bytes(),nil
}
func saveOneEdition(name string, data []byte) error {
 if !strings.EqualFold(filepath.Ext(name),".exe"){return errors.New("choose a new filename ending in .exe")}
 f,err:=os.CreateTemp(filepath.Dir(name),".gta-editor-*.tmp");if err!=nil{return err}
 tmp:=f.Name();defer os.Remove(tmp)
 if _,err=f.Write(data);err==nil{err=f.Sync()};ce:=f.Close();if err!=nil{return err};if ce!=nil{return ce}
 fromDisk,err:=os.ReadFile(tmp);if err!=nil{return err}
 if !bytes.Equal(data,fromDisk){return errors.New("the completed editor failed its disk read-back check")}
 if _,err:=readOne(fromDisk);err!=nil{return err}
 if err:=publishExclusive(tmp,name);err!=nil{return fmt.Errorf("choose an unused name for the new edition: %w",err)};return nil
}
const portTemplate="61849"
const tokenTemplate="50e1913b4795864321ea02da378ba7f8bf98ffeefbeffe31ba73841fb1737568"

// Only two declared application settings get personalized on each launch. Both
// original literal occurrences of the endpoint have the same fixed length.
func configuredEngine(template []byte, port, token string)([]byte,error){
 const address="http://127.0.0.1:"+portTemplate
 if len(port)!=len(portTemplate)||len(token)!=len(tokenTemplate)||bytes.Count(template,[]byte(address))!=2 || bytes.Count(template,[]byte(tokenTemplate))!=1{return nil,errors.New("the embedded interface session settings are invalid")}
 src:=bytes.ReplaceAll(template,[]byte(address),[]byte("http://127.0.0.1:"+port))
 return bytes.Replace(src,[]byte(tokenTemplate),[]byte(token),1),nil
}
