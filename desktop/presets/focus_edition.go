package presets

// Each supported progression writer has a matching native import table and DLL.
// The editor text digest excludes only the three adjustable vehicle-catalogue operands.
const focusDLLFilename = "focus_repair.dll"

type progressionWriter struct {
	imports string
	dll     string
}

var progressionWriters = map[string]progressionWriter{
	"3122867af7a12b099c1f001d25b4a1a65ecc8bab90dee986da50d5d86874bd1d": {
		imports: "8473ab3f435a5d75666a34821f31f5f6ef896bca50be4aeea2ce8d783e2dc7d8",
		dll:     "09394a9521872db0c8d9ac2038db9eb8dab0999136403b340a99675c4d0d3112",
	},
	"3fd42f30ddb607e843d694ab1dd0024129ccbc292fa3dc13d5881cb04f36f6c9": {
		imports: "2014c48e527c82cb1faffca1468308ba9d42a48a0993e2cee850a17ee2d13d4d",
		dll:     "dbf1689c7dc5ffb3d0e19329d6bd22b7618a0ab82643d47ce39d2fc97717e682",
	},
	"fdd89bb8d13944f83b2ee20b78d458c58ceeed122fb3a5354cc21181c8388dd0": {
		imports: "1fcea73d17cc8b385b518986be58e3804acfc728e5fbe98432a0702341fecbee",
		dll:     "dbf1689c7dc5ffb3d0e19329d6bd22b7618a0ab82643d47ce39d2fc97717e682",
	},
	"3cdeff0e043fc51c6de34972fd87d918d6aef1fa8d980a7c5eae87f72ccaf15c": {
		imports: "4f5c39296f13c366f3de42f81f11df2c05f97b1bb9d98e9b7e402c761ca00224",
		dll:     "dbf1689c7dc5ffb3d0e19329d6bd22b7618a0ab82643d47ce39d2fc97717e682",
	},
	"ed16f2c90f5e2f82bf889746cde4d1e832d0471f24eaa6d1ff31193299550d47": {
		imports: "d03e2cc8b48f2493392c27be732e5f4e288c224c0efc802e99729c2200bca8f7",
		dll:     "dbf1689c7dc5ffb3d0e19329d6bd22b7618a0ab82643d47ce39d2fc97717e682",
	},
	"ee274d46e71e4ceac38c6f0e8c42f37feb28deafed13c00d8e79a121cb3bfc1a": {
		imports: "9221d90eb78f967b110f37ee33a008bef3bf44886a382b5ffbb304501c73c0ea",
		dll:     "dbf1689c7dc5ffb3d0e19329d6bd22b7618a0ab82643d47ce39d2fc97717e682",
	},
}
