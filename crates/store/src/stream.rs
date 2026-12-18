//! Count records in one pass, retaining a bounded sample and sparse CSV seek points.
use crate::{scheduler::{Ticket,Kind},table::{self,Table,ROWS}};
use std::{fs::File,io::Read,path::Path};

pub fn supported(p:&Path)->bool{
    matches!(extension(p).as_str(),"xlsx"|"csv"|"tsv"|"tab")
}
fn extension(p:&Path)->String{
    p.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

pub struct Sample {
    pub table:Table,
    pub raw:Vec<Vec<String>>,
    pub excerpt:String,
    pub index:Option<Index>,
    pub sheet:Option<String>,
    pub width:usize,
}

#[derive(Clone)]
pub struct Index {
    sep:u8,
    positions:Vec<csv::Position>,
    pub total:usize,
}

fn fields(r:&csv::StringRecord)->Vec<String>{
    r.iter().take(24).map(|s|s.chars().take(200).collect()).collect()
}

impl Index {
    pub fn page(&self,path:&Path,page:usize)->Option<Vec<Vec<String>>>{
        let _slot=Ticket::acquire(Kind::Preview,||false).ok()?;
        let start=page.checked_mul(8)?;
        let mut r=csv::ReaderBuilder::new().delimiter(self.sep).has_headers(false)
            .from_path(path).ok()?;
        r.seek(self.positions.get(start/256)?.clone()).ok()?;
        r.records().skip(start%256).take(8).map(|v|v.ok().map(|r|fields(&r))).collect()
    }
}

pub fn scan(path:&Path,stop:impl Fn()->bool)->Result<Sample,String>{
    let _slot=Ticket::acquire(Kind::Preview,&stop).map_err(|e|e.to_string())?;
    if !path.metadata().is_ok_and(|m|m.is_file() && m.len()<=32*1024*1024){
        return Err("Choose a local file up to 32 MiB.".into())
    }
    if extension(path)=="xlsx"{return excel(path,&stop)}
    let mut head=vec![0;65536];
    let n=File::open(path).and_then(|mut f|f.read(&mut head)).map_err(|e|e.to_string())?;
    let text=String::from_utf8_lossy(&head[..n]);
    let header=text.lines().find(|l|!l.is_empty()).unwrap_or("");
    let sep=['\t',';',','].into_iter().max_by_key(|s|table::cells(header,*s).len()).unwrap() as u8;
    let mut reader=csv::ReaderBuilder::new().delimiter(sep).from_path(path).map_err(|e|e.to_string())?;
    let cols=reader.headers().map_err(|e|e.to_string())?;
    let width=cols.len();
    let columns=fields(cols);
    let mut rows=Vec::new();
    let mut index=Index{sep,positions:vec![],total:0};
    let mut row=csv::StringRecord::new();
    while reader.read_record(&mut row).map_err(|e|format!("Check the table. {e}"))?{
        if index.total%256==0 {
            if stop(){return Err("Cancelled".into())}
            index.positions.push(row.position().unwrap().clone());
        }
        if rows.len()<ROWS{rows.push(fields(&row));}
        index.total+=1;
    }
    let mut table=table::finish(columns,rows.clone()).ok_or("Choose a table with headers and at least two columns.")?;
    table.total=index.total;
    Ok(Sample{table,raw:rows,excerpt:text.chars().take(16000).collect(),index:Some(index),sheet:None,width})
}

fn excel(path:&Path,stop:&impl Fn()->bool)->Result<Sample,String>{
    use calamine::{Reader,Xlsx,open_workbook};
    let archive=zip::ZipArchive::new(File::open(path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    if archive.len()>2048 || archive.decompressed_size().is_none_or(|s|s>64*1024*1024){
        return Err("This workbook is too large. Export the sheet as CSV.".into())
    }
    drop(archive);
    let mut book:Xlsx<_>=open_workbook(path).map_err(|e:calamine::XlsxError|e.to_string())?;
    let name=book.sheet_names().into_iter().next().ok_or("Empty workbook")?;
    let mut reader=book.worksheet_cells_reader(&name).map_err(|e|e.to_string())?;
    let mut rows:Vec<Vec<String>>=vec![];
    let mut previous=None;
    let mut count=0usize;
    let mut width=0;
    while let Some(cell)=reader.next_cell().map_err(|e|e.to_string())?{
        let (r,c)=cell.get_position();
        if previous!=Some(r){
            if stop(){return Err("Cancelled".into())}
            count+=1;
            if count<=ROWS+1{rows.push(vec![]);}
            previous=Some(r);
        }
        width=width.max(c as usize+1);
        if c>=24 || count>ROWS+1{continue}
        let row=rows.last_mut().unwrap();
        if row.len()<=c as usize{row.resize(c as usize+1,String::new());}
        row[c as usize]=calamine::Data::from(cell.get_value().clone()).to_string().chars().take(200).collect();
    }
    if count<2{return Err("No data on the first worksheet.".into())}
    for row in &mut rows{row.resize(width.min(24),String::new());}
    let mut w=csv::Writer::from_writer(vec![]);
    for row in &rows{w.write_record(row).map_err(|e|e.to_string())?;}
    let excerpt=String::from_utf8(w.into_inner().map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    let mut table=table::finish(rows.remove(0),rows.clone()).ok_or("Expected a table on the first worksheet.")?;
    table.total=count-1;
    Ok(Sample{table,raw:rows,excerpt,index:None,sheet:Some(name),width})
}

#[test]
fn sparse_pages_keep_quoted_lines_and_leading_zeroes(){
    let p=std::env::temp_dir().join(format!("table-{}.csv",std::process::id()));
    let mut text=String::from("ID,Client,Revenue\n");
    for n in 0..1001{text.push_str(&format!("{n:05},\"A\nB\",{n}\n"));}
    std::fs::write(&p,text).unwrap();
    let data=scan(&p,||false).unwrap();
    assert_eq!((data.table.rows.len(),data.table.total),(400,1001));
    assert_eq!(data.index.unwrap().page(&p,125).unwrap()[0],["01000","A\nB","1000"]);
    std::fs::remove_file(p).unwrap();
}
