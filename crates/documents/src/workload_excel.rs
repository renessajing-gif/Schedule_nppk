//! Листы по дисциплинам и листы специальностей с дисциплиной в каждой строке.
use calamine::{open_workbook_auto, Data, Range, Reader};
use schedule_domain::{
    catalogs::normalized,
    schedule::Subgroup,
    workload::{LoadBook, LoadInput},
};
use std::{collections::BTreeMap, path::Path};

pub fn read(path: &Path) -> Result<LoadBook, String> {
    let mut file = open_workbook_auto(path).map_err(|e| e.to_string())?;
    let mut book = LoadBook::default();
    let year = path
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(academic_year);
    for name in file.sheet_names().to_vec() {
        let sheet = file
            .worksheet_range(&name)
            .map_err(|e| format!("{name}: {e}"))?;
        parse(&sheet, &name, year, &mut book).map_err(|e| format!("Лист «{name}»: {e}"))?;
    }
    if book.rows.is_empty() {
        return Err(
            "Не найдена нагрузка. Ожидаются листы дисциплин или специальностей с двумя семестрами."
                .into(),
        );
    }
    Ok(book)
}

fn academic_year(text: &str) -> Option<i32> {
    let text = text
        .replace(['–', '—'], "-")
        .replace(" -", "-")
        .replace("- ", "-");
    text.split(|ch: char| !ch.is_ascii_digit() && ch != '-')
        .find_map(|part| {
            let (first, last) = part.trim_matches('-').split_once('-')?;
            let year = first.parse::<i32>().ok()?;
            ((1900..=9998).contains(&year) && last.parse::<i32>() == Ok(year + 1)).then_some(year)
        })
}

fn parse(
    sheet: &Range<Data>,
    name: &str,
    file_year: Option<i32>,
    book: &mut LoadBook,
) -> Result<(), String> {
    let cell = |row, col| -> Result<String, String> {
        match sheet.get_value((row, col)) {
            Some(Data::Error(e)) => Err(format!("строка {}, столбец {}: {e:?}", row + 1, col + 1)),
            Some(d) => Ok(d
                .to_string()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")),
            None => Ok(String::new()),
        }
    };
    if normalized(&cell(1, 0)?) != "группа" {
        book.skipped.push(name.into());
        return Ok(());
    }
    let by_group = normalized(&cell(1, 1)?).contains("дисциплин");
    // Заголовок семестра, недели, часы, итог. В новом шаблоне C и D — недели.
    let columns = if by_group {
        [(2, 2, 4, 5), (6, 6, 7, 8)]
    } else {
        [(1, 1, 2, 3), (4, 4, 5, 6)]
    };
    for (header, weeks, _, total) in columns {
        if !normalized(&cell(1, header)?).contains("семестр")
            || !normalized(&cell(2, weeks)?).contains("недел")
            || !normalized(&cell(2, total)?).contains("итого")
        {
            return Err("проверьте заголовки семестров, недель и итоговых часов".into());
        }
    }
    let title = cell(0, 0)?;
    let (discipline, year) = if by_group {
        let year = academic_year(&cell(0, 1)?)
            .or_else(|| academic_year(&title))
            .or(file_year)
            .ok_or("укажите учебный год в имени файла, например «нагрузка 2026-2027.xlsx»")?;
        ("", year)
    } else {
        let (subject, years) = title
            .rsplit_once(' ')
            .ok_or("в A1 нужны дисциплина и год, например «История 2026-2027»")?;
        (subject, academic_year(years).ok_or("неверный год в A1")?)
    };
    if book.year != 0 && year != book.year {
        return Err("учебный год на всех листах должен совпадать".into());
    }
    book.year = year;
    let discipline = if normalized(name) == normalized(discipline) {
        name.trim()
    } else {
        discipline
    };
    let (last_row, last_col) = sheet.end().ok_or("пустой лист")?;
    let mut priorities = Vec::new();
    // K содержит ФИО даже на листе, где над ним повторён заголовок «приоритет 1».
    let teacher_col = if by_group { 12 } else { 10 };
    for col in teacher_col + 1..=last_col {
        let header = normalized(&cell(3, col)?);
        if let Some(n) = header.strip_prefix("приоритет") {
            let rank = n
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("некорректный приоритет: {header}"))?;
            priorities.push((rank, col));
        }
    }
    priorities.sort_unstable();
    let mut vacancies = false;
    let mut durations = BTreeMap::new();
    for row in 4..=last_row {
        let group = cell(row, 0)?;
        let key = normalized(&group);
        if key.is_empty() || key.starts_with("итого") || key == "всего" {
            continue;
        }
        if key.starts_with("ваканси") {
            vacancies = true;
            continue;
        }
        let discipline = if by_group {
            cell(row, 1)?
        } else {
            discipline.to_owned()
        };
        if discipline.is_empty() {
            return Err(format!("строка {}: нет дисциплины", row + 1));
        }
        let teacher = cell(row, teacher_col)?;
        let parts: Vec<_> = teacher.split('/').map(str::trim).collect();
        let teachers = match parts.as_slice() {
            [one] => vec![(Subgroup::Whole, *one)],
            [one, two] if !one.is_empty() && !two.is_empty() => {
                vec![(Subgroup::One, *one), (Subgroup::Two, *two)]
            }
            _ => {
                return Err(format!(
                    "строка {}: укажите двух преподавателей через «/»",
                    row + 1
                ))
            }
        };
        let mut rooms = vec![];
        for &(rank, col) in &priorities {
            for number in cell(row, col)?
                .split([',', ';'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                rooms.push((rank, number.to_string()));
            }
        }
        for (semester, (_, week_col, hour_col, total_col)) in [1, 2].into_iter().zip(columns) {
            let number = |col| -> Result<Option<u32>, String> {
                let value = cell(row, col)?;
                if value.is_empty() {
                    return Ok(None);
                }
                value.parse().map(Some).map_err(|_| {
                    format!(
                        "строка {}, столбец {}: ожидалось целое число, получено «{value}»",
                        row + 1,
                        col + 1
                    )
                })
            };
            let mut weeks = number(week_col)?;
            if by_group && semester == 1 && weeks.is_none() {
                weeks = number(3)?;
            }
            let weeks = weeks
                .or_else(|| durations.get(&(key.clone(), semester)).copied())
                .unwrap_or(0);
            if weeks > 53 {
                return Err(format!("строка {}: больше 53 недель", row + 1));
            }
            if !vacancies && weeks > 0 {
                durations.insert((key.clone(), semester), weeks);
            }
            // В C/F формулы деления, которые могут не иметь сохранённого результата.
            let hours = match number(total_col)? {
                Some(h) => h,
                None => number(hour_col)?
                    .unwrap_or(0)
                    .checked_mul(weeks)
                    .ok_or("слишком много часов")?,
            };
            if hours == 0 {
                continue;
            }
            if weeks == 0 {
                return Err(format!(
                    "строка {}: нет числа недель для группы {group}",
                    row + 1
                ));
            }
            for &(subgroup, teacher) in &teachers {
                book.rows.push(LoadInput {
                    group: group.clone(),
                    subgroup,
                    discipline: discipline.clone(),
                    teacher: teacher.into(),
                    semester,
                    hours,
                    weeks: weeks as u16,
                    rooms: rooms.clone(),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specialty_rows_split_only_teacher_and_reuse_group_durations() {
        let mut sheet = Range::new((0, 0), (6, 12));
        for (row, col, text) in [
            (1, 0, "Группа"),
            (1, 1, "Дисциплина, МДК"),
            (1, 2, "I семестр"),
            (1, 6, "II семестр"),
            (2, 2, "недель"),
            (2, 3, "недель"),
            (2, 5, "итого"),
            (2, 6, "недель"),
            (2, 8, "итого"),
            (4, 0, "100/1"),
            (4, 1, "Язык"),
            (4, 2, "12"),
            (4, 5, "24"),
            (4, 6, "11"),
            (4, 8, "22"),
            (4, 12, "  Иванов И.И. / Петров П.П. "),
            (5, 0, "ВАКАНСИЯ"),
            (6, 0, "100/1"),
            (6, 1, "ПА"),
            (6, 5, "18"),
        ] {
            sheet.set_value((row, col), Data::String(text.into()));
        }
        let year = academic_year("нагрузка 2026–2027_для Морозова");
        let mut book = LoadBook::default();
        parse(&sheet, "09.01.03", year, &mut book).unwrap();
        assert_eq!((book.year, book.rows.len()), (2026, 5));
        assert!(book.rows.iter().all(|r| r.group == "100/1"));
        assert_eq!(book.rows[0].teacher, "Иванов И.И.");
        assert_eq!(book.rows[1].teacher, "Петров П.П.");
        assert_eq!(book.rows[0].subgroup, Subgroup::One);
        assert_eq!(book.rows[1].subgroup, Subgroup::Two);
        assert_eq!(book.rows[2].hours, 22);
        assert_eq!(book.rows[4].weeks, 12);
        assert!(book.rows[4].teacher.is_empty());
        sheet.set_value((4, 12), Data::String("Иванов/Петров/Сидоров".into()));
        assert!(parse(&sheet, "09.01.03", year, &mut LoadBook::default()).is_err());
    }
}
