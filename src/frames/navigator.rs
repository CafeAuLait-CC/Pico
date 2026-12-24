//! Keep non-Send codec state on one worker while stepping forward. Holding
//! decoded pixels is bounded independently of the number of frames.
use super::*;
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

#[derive(Clone)]
pub struct Navigator {
    file: Sequence,
    requests: mpsc::Sender<Request>,
}
struct Request {
    index: usize,
    end: usize,
    cancel: Arc<AtomicBool>,
    reply: mpsc::Sender<Result<(Arc<Still>, f64)>>,
}

impl Navigator {
    pub fn new(file: Sequence) -> Result<Self> {
        let (requests, input) = mpsc::channel::<Request>();
        let reader = file.clone();
        std::thread::Builder::new()
            .name("pico-frames".into())
            .spawn(move || {
                let mut stream = None;
                let mut at = 0;
                let mut elapsed = Vec::with_capacity(reader.count());
                let mut recent = VecDeque::<(usize, Arc<Still>)>::new();
                loop {
                    let req = match input.recv_timeout(Duration::from_secs(12)) {
                        Ok(r) => r,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            stream = None;
                            recent.clear();
                            let Ok(r) = input.recv() else { break };
                            r
                        }
                    };
                    let index = req.index;
                    let read = || -> Result<(Arc<Still>, f64)> {
                        let mut still = recent
                            .iter()
                            .find(|(i, _)| *i == index)
                            .map(|(_, s)| s.clone());
                        // Only the requested pixels are cached. A group preview also
                        // needs the durations of intervening frames, at most 32 KiB.
                        let target = if req.end > elapsed.len() {
                            req.end
                        } else if still.is_none() {
                            index
                        } else {
                            0
                        };
                        if target > 0 {
                            if (still.is_none() && index <= at) || stream.is_none() {
                                stream = Some(reader.stream()?);
                                at = 0;
                            }
                            let decoder = stream.as_mut().context(tr!("无法打开解码器"))?;
                            while at < target {
                                ensure!(!req.cancel.load(Ordering::Acquire), tr!("已停止取帧"));
                                let frame =
                                    decoder.frames.next().context(tr!("动图缺少画面"))??;
                                at += 1;
                                if elapsed.len() < at {
                                    let (n, d) = frame.delay().numer_denom_ms();
                                    elapsed.push(n as f64 / d.max(1) as f64);
                                }
                                if at == index && still.is_none() {
                                    let chosen = Arc::new(decoder.convert(frame)?);
                                    let limit =
                                        ((32 << 20) / chosen.image.len().max(1)).clamp(1, 12);
                                    while recent.len() >= limit {
                                        recent.pop_front();
                                    }
                                    recent.push_back((index, chosen.clone()));
                                    still = Some(chosen);
                                }
                            }
                        }
                        Ok((
                            still.context(tr!("缺少起始帧"))?,
                            elapsed[index - 1..req.end].iter().sum(),
                        ))
                    };
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
                        .unwrap_or_else(|_| Err(anyhow::anyhow!(trf!("无法解码第 {index} 帧"))));
                    if result.is_err() {
                        stream = None;
                    }
                    _ = req.reply.send(result);
                }
            })?;
        Ok(Self { file, requests })
    }
    pub fn file(&self) -> &Sequence {
        &self.file
    }
    pub fn get(&self, index: usize, cancel: Arc<AtomicBool>) -> Result<Arc<Still>> {
        self.group(index, index, cancel).map(|v| v.0)
    }
    pub fn group(
        &self,
        index: usize,
        end: usize,
        cancel: Arc<AtomicBool>,
    ) -> Result<(Arc<Still>, f64)> {
        ensure!(
            (1..=self.file.count()).contains(&index) && index <= end && end <= self.file.count(),
            tr!("帧号超出范围")
        );
        let (reply, output) = mpsc::channel();
        self.requests
            .send(Request {
                index,
                end,
                cancel,
                reply,
            })
            .map_err(|_| anyhow::anyhow!(tr!("解码器已关闭")))?;
        output.recv().context(tr!("解码器已关闭"))?
    }
}
