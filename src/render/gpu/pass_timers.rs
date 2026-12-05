#[derive(Clone, Copy)]
pub enum Mark {
    Shadows,
    IndirectLight,
    Occlusion,
    World,
    Clouds,
    Atmosphere,
    AtmosphereEnd,
    Post,
    End,
}

pub type PassTimes = [(&'static str, f32); 7];
const MARKS: usize = Mark::End as usize + 1;

#[derive(Default)]
pub struct PassTimers {
    queries: Option<[u32; MARKS]>,
    pending: bool,
    pub times: Option<PassTimes>,
}

impl PassTimers {
    pub unsafe fn sample(&mut self, enabled: bool, frame: usize) -> Option<&[u32; MARKS]> {
        if !enabled || !gl::QueryCounter::is_loaded() {
            self.times = None;
            return None;
        }
        let queries = self.queries.get_or_insert_with(|| {
            let mut ids = [0; MARKS];
            gl::GenQueries(MARKS as i32, ids.as_mut_ptr());
            ids
        });
        if self.pending {
            let mut ready = 0;
            gl::GetQueryObjectiv(
                queries[Mark::End as usize],
                gl::QUERY_RESULT_AVAILABLE,
                &mut ready,
            );
            if ready == 0 {
                return None;
            }
            let timestamps = queries.map(|id| {
                let mut ns = 0;
                gl::GetQueryObjectui64v(id, gl::QUERY_RESULT, &mut ns);
                ns
            });
            let ms = |from: Mark, to: Mark| {
                timestamps[to as usize].saturating_sub(timestamps[from as usize]) as f32 / 1e6
            };
            use Mark::*;
            self.times = Some([
                ("Тени", ms(Shadows, IndirectLight)),
                ("Обновление карты GI", ms(IndirectLight, Occlusion)),
                ("Глубина и Hi-Z", ms(Occlusion, World)),
                ("Мир, модели, GI и MSAA", ms(World, Clouds)),
                ("Облака", ms(Clouds, Atmosphere)),
                ("Атмосфера и туман", ms(Atmosphere, AtmosphereEnd)),
                ("Сглаживание и вывод", ms(Post, End)),
            ]);
            self.pending = false;
        }
        if frame.is_multiple_of(4) {
            self.pending = true;
            Some(queries)
        } else {
            None
        }
    }
}

impl Drop for PassTimers {
    fn drop(&mut self) {
        if let Some(ids) = &self.queries {
            unsafe { gl::DeleteQueries(MARKS as i32, ids.as_ptr()) }
        }
    }
}
