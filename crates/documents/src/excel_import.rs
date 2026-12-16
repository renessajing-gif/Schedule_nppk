//! Чтение реальных .xlsx/.xls/.xlsb. Excel устанавливать не требуется.
use calamine::{open_workbook_auto, Data, Reader};
use std::path::Path;
#[derive(Debug)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<(usize, Vec<String>)>,
}
pub fn sheets(path: impl AsRef<Path>) -> Result<Vec<String>, String> {
    let workbook = open_workbook_auto(path).map_err(|e| e.to_string())?;
    Ok(workbook.sheet_names().to_vec())
}
/// `header_row` — номер строки Excel, начиная с 1. Формулы намеренно не вычисляем
/// и не доверяем устаревшему cached value: пользователь должен вставить значения.
pub fn read(path: impl AsRef<Path>, sheet: &str, header_row: usize) -> Result<Table, String> {
    if header_row == 0 {
        return Err("Нумерация строк начинается с 1".into());
    }
    let mut workbook = open_workbook_auto(path).map_err(|e| e.to_string())?;
    let range = workbook.worksheet_range(sheet).map_err(|e| e.to_string())?;
    let formulas = workbook
        .worksheet_formula(sheet)
        .map_err(|e| e.to_string())?;
    let (start_row, start_col) = range.start().ok_or("Пустой лист")?;
    let (end_row, end_col) = range.end().ok_or("Пустой лист")?;
    let header = u32::try_from(header_row - 1).map_err(|_| "Слишком большой номер строки")?;
    if header < start_row || header > end_row {
        return Err("Строка заголовка вне данных листа".into());
    }
    let values = |row| {
        (start_col..=end_col)
            .map(|col| {
                if formulas
                    .get_value((row, col))
                    .is_some_and(|f| !f.is_empty())
                {
                    return "#EXCEL_ERROR:формула".into();
                }
                match range.get_value((row, col)) {
                    Some(Data::Error(e)) => format!("#EXCEL_ERROR:{e:?}"),
                    Some(value) => value.to_string(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
    };
    let headers = values(header);
    if headers.iter().all(|s| s.trim().is_empty()) {
        return Err("Пустая строка заголовка".into());
    }
    let rows = (header + 1..=end_row)
        .map(|row| (row as usize + 1, values(row)))
        .collect();
    Ok(Table { headers, rows })
}
