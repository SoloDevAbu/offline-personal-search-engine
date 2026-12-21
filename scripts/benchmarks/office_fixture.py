"""Deterministic minimal Office packages. Only original synthetic text."""
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED, ZIP_STORED

NS = "http://schemas.openxmlformats.org/"
OFFICE = NS+"officeDocument/2006/relationships"
WORD = NS+"wordprocessingml/2006/main"
SHEET = NS+"spreadsheetml/2006/main"
PRES = NS+"presentationml/2006/main"
DRAW = NS+"drawingml/2006/main"

def rels(*links):
    return f'<Relationships xmlns="{NS}package/2006/relationships">' + ''.join(
        f'<Relationship Id="r{i}" Type="{OFFICE}/{kind}" Target="{path}"/>'
        for i,(kind,path) in enumerate(links,1)) + '</Relationships>'

def archive(parts, compressed=True):
    buf = BytesIO()
    with ZipFile(buf,"w") as z:
        for name,data in parts.items():
            z.writestr(ZipInfo(name), data, ZIP_DEFLATED if compressed else ZIP_STORED)
    return buf.getvalue()

def package(kind, rows=0, revision="Mercury"):
    main,ext = {"docx":("word/document.xml","wordprocessingml.document"),
                "xlsx":("xl/workbook.xml","spreadsheetml.sheet"),
                "pptx":("ppt/presentation.xml","presentationml.presentation")}[kind]
    parts={"_rels/.rels":rels(("officeDocument",main))}
    types={main:ext+".main"}
    def add(path,tag,body):
        types[path]=ext.split(".")[0]+"."+tag
        parts[path]=body
    def line(i):
        end=" Finalsection" if i==rows-1 else ""
        return f"The library guide {i} to offline storage and privacy.{end}"
    if kind=="docx":
        def para(s):
            return f'<w:p><w:r><w:t>{s}</w:t></w:r></w:p>'
        parts[main]=f'''<w:document xmlns:w="{WORD}" xmlns:r="{OFFICE}"><w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Project timeline</w:t></w:r></w:p>
<w:p><w:r><w:t>Employ</w:t></w:r><w:r><w:t>ment agreement for {revision} · Café &amp; Ω</w:t></w:r></w:p>
<w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>Invisible</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc>{para("Milestone")}</w:tc><w:tc>{para("Onboarding")}</w:tc></w:tr></w:tbl>
<w:p><w:r><w:txbxContent>{para("Textbox")}</w:txbxContent></w:r></w:p>
<w:p><w:r><w:footnoteReference w:id="1"/><w:endnoteReference w:id="1"/></w:r></w:p>
{''.join(para(line(i)) for i in range(rows))}
<w:sectPr><w:headerReference w:type="default" r:id="r1"/><w:footerReference w:type="default" r:id="r2"/></w:sectPr>
</w:body></w:document>'''
        parts["word/_rels/document.xml.rels"]=rels(("header","header1.xml"),("footer","footer1.xml"),("footnotes","footnotes.xml"),("endnotes","endnotes.xml"))
        for tag,root,body in [("header","hdr","Letterhead"),("footer","ftr","Signature")]:
            add(f"word/{tag}1.xml",tag,f'<w:{root} xmlns:w="{WORD}">{para(body)}</w:{root}>')
        for tag,body in [("footnote","Citation"),("endnote","Addendum")]:
            add(f"word/{tag}s.xml",tag+"s",f'<w:{tag}s xmlns:w="{WORD}"><w:{tag} w:id="1">{para(body)}</w:{tag}></w:{tag}s>')
    elif kind=="xlsx":
        parts[main]=f'''<workbook xmlns="{SHEET}" xmlns:r="{OFFICE}"><sheets>
<sheet name="Summary" sheetId="1" r:id="r1"/><sheet name="Q4" sheetId="2" r:id="r2"/>
<sheet name="Concealed" sheetId="3" state="veryHidden" r:id="r3"/></sheets></workbook>'''
        parts["xl/_rels/workbook.xml.rels"]=rels(*[("worksheet",f"worksheets/sheet{i}.xml") for i in range(1,4)],("sharedStrings","sharedStrings.xml"),("styles","styles.xml"))
        add("xl/sharedStrings.xml","sharedStrings",f'<sst xmlns="{SHEET}"><si><r><t xml:space="preserve">Annual </t></r><r><t>revenue forecast</t></r></si><si><t>Undisclosed</t></si></sst>')
        add("xl/styles.xml","styles",f'<styleSheet xmlns="{SHEET}"><numFmts count="2"><numFmt numFmtId="166" formatCode="yyyy-mm-dd h:mm:ss"/><numFmt numFmtId="165" formatCode=";;;"/></numFmts><cellXfs count="4"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="165"/><xf numFmtId="166"/></cellXfs></styleSheet>')
        def cell(ref,s):
            return f'<c r="{ref}" t="inlineStr"><is><t>{s}</t></is></c>'
        for i,body in enumerate([
            f'<row r="1">{cell("A1","Invoice register")}</row>',
            f'''<row r="17"><c r="B17" t="s"><v>0</v></c><c r="C17" t="b"><v>1</v></c><c r="D17" s="1"><v>45292</v></c>
<c r="E17"><f>12345+1</f><v>12346</v></c><c r="F17"><f>Uncached</f></c><c r="G17" t="s"><v>1</v></c>
<c r="H17" s="2"><v>98765</v></c><c r="I17" s="3"><v>46108.68055555555</v></c></row>
<row r="18" hidden="1">{cell("A18","Invisible")}</row>'''+
            ''.join(f'<row r="{j+20}">{cell("A"+str(j+20),line(j))}</row>' for j in range(rows))+
            f'<row r="1048576">{cell("XFD1048576","Sparseedge")}</row>',
            f'<row r="1">{cell("A1","Confidential")}</row>'],1):
            add(f"xl/worksheets/sheet{i}.xml","worksheet",f'<worksheet xmlns="{SHEET}"><dimension ref="A1:XFD1048576"/><cols><col min="7" max="7" hidden="1"/></cols><sheetData>{body}</sheetData></worksheet>')
    else:
        ns=f'xmlns:p="{PRES}" xmlns:a="{DRAW}" xmlns:r="{OFFICE}"'
        parts[main]=f'<p:presentation {ns}><p:sldIdLst><p:sldId id="256" r:id="r2"/><p:sldId id="257" r:id="r1"/></p:sldIdLst></p:presentation>'
        parts["ppt/_rels/presentation.xml.rels"]=rels(("slide","slides/slide1.xml"),("slide","slides/slide2.xml"))
        parts["ppt/slides/_rels/slide1.xml.rels"]=rels(("notesSlide","../notesSlides/notesSlide1.xml"))
        def shape(s):
            return f'<p:sp><p:txBody><a:p><a:r><a:t>{s}</a:t></a:r></a:p></p:txBody></p:sp>'
        for n,content in [(2,shape("Project timeline")),(1,'<p:grpSp>'+shape("Distributed systems architecture")+'</p:grpSp>'+''.join(shape(line(i)) for i in range(rows)))]:
            add(f"ppt/slides/slide{n}.xml","slide",f'<p:sld {ns}><p:cSld><p:spTree>{content}</p:spTree></p:cSld></p:sld>')
        add("ppt/notesSlides/notesSlide1.xml","notesSlide",f'<p:notes {ns}><p:cSld><p:spTree>{shape("Discuss replication strategy")}</p:spTree></p:cSld></p:notes>')
    parts["[Content_Types].xml"]=f'<Types xmlns="{NS}package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'+''.join(
        f'<Override PartName="/{p}" ContentType="application/vnd.openxmlformats-officedocument.{t}+xml"/>' for p,t in types.items())+'</Types>'
    return parts

if __name__=="__main__":
    folder=Path("fixtures/office")
    folder.mkdir(exist_ok=True)
    for name,kind in [("Agreement","docx"),("Forecast","xlsx"),("Architecture","pptx")]:
        (folder/f"{name}.{kind}").write_bytes(archive(package(kind)))
    for revision in ["Mercury","Neptune"]:
        (folder/f"{revision}.docx").write_bytes(archive(package("docx",revision=revision),False))
